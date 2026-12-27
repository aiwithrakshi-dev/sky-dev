//! The hands that use a real computer, on one that writes everything down.

// A crash is how a test fails, and the log shows how long stopping took.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use sky_core::{
    Access, BackgroundHands, ControlHands, HandedOver, Hands, Move, Secrets, Session,
    look_at_window,
};
use sky_fake_desktop::FakeComputer;
use sky_platform::{Element, Key, MouseButton, PlatformError, Point, Rect, WindowId};
use tokio::time::{sleep, timeout};

struct Test {
    computer: FakeComputer,
    session: Arc<Session>,
    access: Arc<Access>,
}

impl Test {
    fn new() -> Self {
        let computer = FakeComputer::default();
        {
            let mut state = computer.state();
            state.windows = vec![
                FakeComputer::window(1, "Mail", "Inbox"),
                FakeComputer::window(2, "Notes", "Shopping"),
            ];
            state.controls = vec![
                FakeComputer::control(1, "button", "Send"),
                FakeComputer::control(2, "text field", "Message"),
            ];
        }
        let session = Arc::<Session>::default();
        let access = Arc::new(Access::new(computer.platform(), session.clone()));
        Self {
            computer,
            session,
            access,
        }
    }

    fn control(&self) -> ControlHands {
        ControlHands::new(self.access.clone())
    }

    fn element(&self, index: usize) -> Element {
        self.computer.state().controls[index].clone()
    }

    fn input(&self) -> Vec<String> {
        self.computer.state().input.clone()
    }

    fn done(&self) -> Vec<String> {
        self.computer.state().done.clone()
    }
}

fn click(element: &Element) -> Move {
    Move::Click {
        at: element.bounds.center(),
        element: Some(element.clone()),
        button: MouseButton::Left,
        count: 1,
    }
}

#[tokio::test]
async fn clicks_follow_a_control_that_moved() {
    let test = Test::new();
    let step = click(&test.element(0));
    test.computer.state().controls[0].bounds.y += 50.0;
    test.control().act(&step).await.unwrap();
    assert_eq!(test.input(), ["move 140,160", "click Left 1"]);
}

#[tokio::test]
async fn a_long_text_is_clicked_where_it_can_be_seen() {
    // The model saw a letter that is higher than the display.
    let whole = Rect::new(100.0, -500.0, 700.0, 1600.0);
    let in_view = Rect::new(100.0, 200.0, 700.0, 160.0);
    let test = Test::new();
    let clicks = async |at: Point, in_sight: Option<Point>| {
        let mut element = test.element(1);
        element.bounds = whole;
        {
            let mut state = test.computer.state();
            state.controls[1].bounds = in_view;
            state.in_sight = in_sight;
            state.input.clear();
        }
        let step = Move::Click {
            at,
            element: Some(element),
            button: MouseButton::Left,
            count: 1,
        };
        test.control().act(&step).await.unwrap();
        test.input()[0].clone()
    };
    let middle = whole.center();
    assert_eq!(clicks(middle, None).await, "move 450,280");
    // Something lies over its middle.
    let above = Some(Point::new(450.0, 224.0));
    assert_eq!(clicks(middle, above).await, "move 450,224");
    // The model has named the place itself.
    let chosen = Point::new(300.0, 250.0);
    assert_eq!(clicks(chosen, above).await, "move 300,250");
    let out_of_view = Point::new(300.0, 900.0);
    assert_eq!(clicks(out_of_view, None).await, "move 450,280");
}

#[tokio::test]
async fn nothing_is_clicked_if_the_control_became_something_else() {
    type Change = fn(&mut Element);
    let changes: [(Change, PlatformError); 4] = [
        (
            |element| element.label = "Delete all".to_owned(),
            PlatformError::ControlChanged,
        ),
        (
            |element| element.enabled = false,
            PlatformError::ControlChanged,
        ),
        (
            |element| element.secure = true,
            PlatformError::ControlChanged,
        ),
        (|element| element.id = 7, PlatformError::ControlGone),
    ];
    for (change, expected) in changes {
        let test = Test::new();
        let step = click(&test.element(0));
        change(&mut test.computer.state().controls[0]);
        assert_eq!(test.control().act(&step).await, Err(expected.clone()));
        assert!(test.input().is_empty(), "{expected:?}");
        // The same holds without the mouse.
        let background = BackgroundHands::new(test.access.clone());
        assert_eq!(background.act(&step).await, Err(expected));
        assert!(test.done().is_empty());
    }
}

#[tokio::test]
async fn nothing_is_clicked_where_a_control_was_scrolled_away() {
    let test = Test::new();
    let step = click(&test.element(0));
    test.computer.state().controls[0].bounds.height = 0.0;
    let gone = Err(PlatformError::ControlGone);
    assert_eq!(test.control().act(&step).await, gone);
    assert!(test.input().is_empty());
    // Without the mouse it does not have to be in sight.
    let background = BackgroundHands::new(test.access.clone());
    assert_eq!(background.act(&step).await, Ok(()));
}

/// The gate has judged the control, and nobody has judged what lies over it.
#[tokio::test]
async fn nothing_is_clicked_through_what_lies_over_a_control() {
    let test = Test::new();
    let step = click(&test.element(0));
    let there = |role, label| Some(FakeComputer::control(9, role, label));
    for (role, label) in [("button", "Delete draft"), ("text", "Ana Ruiz")] {
        test.computer.state().on_top = there(role, label);
        let clicked = test.control().act(&step).await;
        assert_eq!(clicked, Err(PlatformError::Covered), "{role} {label}");
        assert!(test.input().is_empty(), "{role} {label}");
    }
    // It is only on its way out, such as the window that was in front.
    let (computer, hands) = (test.computer.clone(), test.control());
    let act = {
        let step = step.clone();
        tokio::spawn(async move { hands.act(&step).await })
    };
    sleep(Duration::from_millis(100)).await;
    computer.state().on_top = None;
    assert_eq!(act.await.unwrap(), Ok(()));
    let clicks = ["move 140,110", "click Left 1"];
    assert_eq!(test.input(), clicks);
    // Pages draw a box of their own over the real one, with its name beside it.
    test.computer.state().on_top = there("text", "Send");
    test.computer.state().input.clear();
    assert_eq!(test.control().act(&step).await, Ok(()));
    assert_eq!(test.input(), clicks);
}

#[tokio::test]
async fn typing_stops_in_the_middle() {
    let test = Test::new();
    let hands = test.control();
    let task = tokio::spawn(async move {
        // About a second of typing.
        hands.act(&Move::TypeText("word ".repeat(900))).await
    });
    sleep(Duration::from_millis(100)).await;
    let start = Instant::now();
    test.session.stop();
    task.abort();
    test.access.let_go().unwrap();
    let time = start.elapsed();
    println!("stopped while typing in {time:?}");
    assert!(time < Duration::from_millis(100));

    let input = test.input();
    assert!(input.len() > 1, "it had not started yet");
    sleep(Duration::from_millis(100)).await;
    // Letting go was the last thing that happened.
    assert_eq!(test.input(), input);
    assert_eq!(input.last().unwrap(), "release all");
}

#[tokio::test]
async fn typing_stops_when_the_user_takes_over() {
    let test = Test::new();
    let hands = test.control();
    let task = tokio::spawn(async move { hands.act(&Move::TypeText("word ".repeat(900))).await });
    sleep(Duration::from_millis(100)).await;
    test.session.pause();
    assert_eq!(task.await.unwrap(), Err(PlatformError::Interrupted));
}

#[tokio::test]
async fn passwords_are_not_typed_even_if_the_field_appears_late() {
    let test = Test::new();
    test.computer.state().typing_is_secret = true;
    let hands = test.control();
    for step in [
        Move::TypeText("hunter2".into()),
        Move::PressKeys(vec![Key::Meta, Key::Char('v')]),
        Move::PressKeys(vec![Key::Char('a')]),
    ] {
        assert_eq!(hands.act(&step).await, Err(PlatformError::PasswordField));
    }
    assert!(test.input().is_empty());
    // Leaving the field is fine.
    hands
        .act(&Move::PressKeys(vec![Key::Escape]))
        .await
        .unwrap();
}

#[tokio::test]
async fn nothing_is_typed_into_the_panel() {
    let test = Test::new();
    test.computer.state().ours_in_front = true;
    test.control()
        .act(&Move::TypeText("hello".into()))
        .await
        .unwrap();
    assert_eq!(test.done(), ["front 1"]);
    assert_eq!(test.input(), ["type hello"]);
}

#[tokio::test]
async fn the_mouse_leaves_the_windows_of_sky_dev_alone() {
    let test = Test::new();
    let hands = test.control();
    let (send, message) = (test.element(0), test.element(1));
    let (over, beside) = (send.bounds.center(), message.bounds.center());
    // Its card came up over the button.
    {
        let mut state = test.computer.state();
        state.ours = Some(send.bounds);
        state.pointer = Some(over);
    }
    let scroll = Move::Scroll {
        at: Some(over),
        element: None,
        right: 0,
        down: 3,
    };
    for step in [
        click(&send),
        Move::Drag {
            from: over,
            to: beside,
        },
        scroll.clone(),
    ] {
        let result = hands.act(&step).await;
        assert_eq!(result, Err(PlatformError::OwnWindow), "{step:?}");
    }
    assert!(test.input().is_empty(), "{:?}", test.input());

    // The card is gone.
    test.computer.state().ours = None;
    hands.act(&scroll).await.unwrap();
    assert_eq!(test.input(), ["scroll 0,3"]);
}

#[tokio::test]
async fn a_drag_lets_go_when_it_is_interrupted() {
    let test = Test::new();
    let hands = test.control();
    let (from, to) = (
        test.element(0).bounds.center(),
        test.element(1).bounds.center(),
    );
    let task = tokio::spawn(async move { hands.act(&Move::Drag { from, to }).await });
    while !test.input().contains(&"press".to_owned()) {
        sleep(Duration::from_millis(5)).await;
    }
    test.session.pause();
    assert_eq!(task.await.unwrap(), Err(PlatformError::Interrupted));
    assert_eq!(test.input().last().unwrap(), "release all");
}

#[tokio::test]
async fn apps_and_windows_are_found_by_name() {
    let test = Test::new();
    let hands = test.control();
    // It is open, so its window comes to the front.
    hands.act(&Move::OpenApp("notes".into())).await.unwrap();
    assert_eq!(test.done(), ["front 2"]);
    hands.act(&Move::FocusWindow("inbox".into())).await.unwrap();
    assert_eq!(test.done()[1], "front 1");
    // This one has to start first.
    hands.act(&Move::OpenApp("Paint".into())).await.unwrap();
    assert_eq!(test.done()[2..], ["open Paint false", "front 99"]);

    let error = hands
        .act(&Move::FocusWindow("Calendar".into()))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("“Inbox”"), "{error}");
    let error = hands.act(&Move::OpenApp("Nothing".into())).await;
    assert_eq!(error, Err(PlatformError::NoSuchApp("Nothing".into())));
}

#[tokio::test]
async fn an_app_that_is_open_already_is_not_waited_for() {
    let test = Test::new();
    test.computer.state().is_open_already = Some(WindowId(2));
    let (hands, step) = (test.control(), Move::OpenApp("Outlook".into()));
    let opening = timeout(Duration::from_secs(5), hands.act(&step));
    opening.await.unwrap().unwrap();
    // Not the app itself, which was in front before its window was.
    assert_eq!(test.done(), ["open Outlook false", "front 2"]);
}

#[tokio::test]
async fn the_background_leaves_mouse_and_keyboard_alone() {
    let test = Test::new();
    let hands = BackgroundHands::new(test.access.clone());
    let (button, field) = (test.element(0), test.element(1));
    hands.work_in(WindowId(1));
    hands.act(&click(&field)).await.unwrap();
    hands.act(&Move::TypeText("hello".into())).await.unwrap();
    hands.act(&click(&button)).await.unwrap();
    hands
        .act(&Move::FocusWindow("Shopping".into()))
        .await
        .unwrap();
    assert_eq!(hands.window(), Some(WindowId(2)));
    assert_eq!(test.done(), ["2: Insert(\"hello\")", "1: Press"]);

    // Not possible without them: dragging, keys, and typing nowhere.
    let at = button.bounds.center();
    for step in [
        Move::Drag { from: at, to: at },
        Move::PressKeys(vec![Key::Control, Key::Char('b')]),
        Move::TypeText("hello".into()),
        Move::Click {
            at,
            element: None,
            button: MouseButton::Left,
            count: 1,
        },
    ] {
        assert_eq!(hands.act(&step).await, Err(PlatformError::NeedsControl));
    }
    assert!(test.input().is_empty());
}

/// The window in front is the user's own. It may be a chat.
#[tokio::test]
async fn the_background_never_looks_at_another_window_instead() {
    let test = Test::new();
    let platform = test.computer.platform();
    let hands = BackgroundHands::new(test.access.clone());
    let secrets = Secrets::default();
    let look = || look_at_window(&platform, &hands, &secrets, 1280).unwrap();
    hands.work_in(WindowId(2));
    let title = |seen: &sky_core::Observation| Some(seen.window.as_ref()?.title.clone());
    assert_eq!(title(&look()).as_deref(), Some("Shopping"));

    // Its app does not answer for a moment, and then it was closed.
    let shopping = test.computer.state().windows[1].clone();
    for is_closed in [false, true] {
        {
            let mut state = test.computer.state();
            state.done.clear();
            state.busy = Some(WindowId(2));
            if is_closed {
                state.windows.retain(|window| window.id != WindowId(2));
            }
        }
        let seen = look();
        assert!(seen.window.is_none() && seen.shots.is_empty());
        assert!(seen.one_window);
        assert!(test.done().is_empty(), "{:?}", test.done());
        assert_eq!(hands.window(), Some(WindowId(2)));
    }

    // It goes on where it was.
    {
        let mut state = test.computer.state();
        state.busy = None;
        state.windows.push(shopping);
    }
    assert_eq!(title(&look()).as_deref(), Some("Shopping"));
}

#[tokio::test]
async fn a_window_that_the_user_opens_is_not_the_app_that_starts() {
    let test = Test::new();
    test.computer.state().opened_by_user = Some(FakeComputer::window(7, "Chat", "Mum"));
    let hands = BackgroundHands::new(test.access.clone());
    hands.act(&Move::OpenApp("Paint".into())).await.unwrap();
    assert_eq!(hands.window(), Some(WindowId(99)));
}

#[tokio::test(start_paused = true)]
async fn a_word_in_a_title_does_not_make_it_that_app() {
    let mine = [
        ("Word", "Change your password - My Bank"),
        ("Mail", "Inbox - ana@gmail.com"),
        ("Excel", "An excellent recipe"),
    ];
    for (app, title) in mine {
        // It is slow, and the user has something else open.
        let test = Test::new();
        let mine = FakeComputer::window(5, "Browser", title);
        test.computer.state().windows = vec![mine];
        test.computer.state().start_takes = Some(Duration::from_secs(4));
        let hands = BackgroundHands::new(test.access.clone());
        let error = hands.act(&Move::FocusWindow(app.into())).await.unwrap_err();
        assert!(matches!(error, PlatformError::NoSuchWindow { .. }), "{app}");
        hands.act(&Move::OpenApp(app.into())).await.unwrap();
        assert_eq!(hands.window(), Some(WindowId(99)), "{app}");
    }
    // It is found by what it is called, and by what the title ends with.
    let test = Test::new();
    test.computer.state().windows = vec![
        FakeComputer::window(5, "Browser", "Word of the day"),
        FakeComputer::window(6, "WINWORD", "A letter - Word"),
    ];
    let hands = BackgroundHands::new(test.access.clone());
    for name in ["Word", "a letter", "A letter - Wo"] {
        hands.act(&Move::FocusWindow(name.into())).await.unwrap();
        assert_eq!(hands.window(), Some(WindowId(6)), "{name}");
    }
    let page = Move::FocusWindow("the day".into());
    hands.act(&page).await.unwrap();
    assert_eq!(hands.window(), Some(WindowId(5)));
}

#[tokio::test]
async fn the_mouse_continues_where_the_background_left_off() {
    let test = Test::new();
    let background = Arc::new(BackgroundHands::new(test.access.clone()));
    let field = test.element(1);
    background.work_in(WindowId(2));
    background.act(&click(&field)).await.unwrap();
    test.computer.state().silent_app = true;
    let text = Move::TypeText("hello".into());
    assert_eq!(
        background.act(&text).await,
        Err(PlatformError::NeedsControl)
    );

    let hands = HandedOver::new(background.clone(), Arc::new(test.control()));
    hands.act(&text).await.unwrap();
    assert!(!background.in_background());
    assert_eq!(test.done(), ["front 2"]);
    assert_eq!(test.input(), ["move 140,210", "click Left 1", "type hello"]);
    hands.act(&text).await.unwrap();
    assert_eq!(test.input().len(), 4);
}
