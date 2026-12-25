//! Notices when the user has done what a guide showed them.
//!
//! It knows where the mouse was pressed, that some key went down but never
//! which one, and what became of the control that was pointed out. A mistake
//! costs little: after a step that was taken for done too early, the model sees
//! in the next picture that it was not, and for a step that was not noticed
//! there is always the button "I did it".

use std::time::{Duration, Instant};

use sky_platform::{Element, MouseButton, OpenWindow, Point, Rect, UserEvent, UserInput};

use crate::Move;

/// After a click. By then the app has shown what came of it, and it was not the
/// first half of a double click.
const SETTLED: Duration = Duration::from_millis(700);
/// After typing, because people stop to think while they write. Also after
/// something else that has led somewhere else.
const THINKING: Duration = Duration::from_millis(2500);
/// After something else, while the step can still be done. Most likely the user
/// is on the way to it.
const DETOUR: Duration = Duration::from_secs(8);
/// Each time the same step is shown again, the wait after something else gets
/// longer, up to this many times.
const MOST_PATIENCE: u32 = 4;
/// Nobody holds a button for this long. The system did not tell that it was
/// let go.
const HELD_TOO_LONG: Duration = Duration::from_secs(10);
/// How far from a spot without a control a click may be, in screen units. Also
/// how far something has to be dragged.
const REACH: f64 = 48.0;

/// What can be told about the screen without taking a picture of it.
#[derive(Debug, Clone, Default)]
pub struct Glance {
    /// The controls that are pointed out, as they are now. Those that are gone
    /// are missing.
    pub controls: Vec<Element>,
    /// The window in front that is not one of Sky-Dev's own.
    pub front: Option<OpenWindow>,
}

/// What shows that a step was done.
#[derive(Debug, Clone, PartialEq)]
enum Sign {
    Click {
        button: MouseButton,
        count: u8,
    },
    Drag,
    Scroll,
    Keys,
    Text,
    /// A window of this app is in front.
    App(String),
    /// The window with this title is in front.
    Window(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Followed {
    /// The step is done. This many of the events belong to it, and the rest
    /// may already be the next one.
    Did(usize),
    /// The user did something else and is quiet again, or what was pointed
    /// out is gone.
    Else,
}

/// Follows one step, from when it is shown until it is done.
#[derive(Debug)]
pub(crate) struct Follow {
    sign: Sign,
    /// The control that was pointed out, as it was last seen, for as long as it
    /// can be followed.
    control: Option<Element>,
    /// Where a click has to be. `None` while the control is out of sight.
    area: Option<Rect>,
    /// How often this step was shown in a row.
    times: u32,
    /// What came before this is no detour.
    since: Instant,
    /// Since when the control has had the keyboard.
    focused: Option<Instant>,
    /// Since when it has been gone.
    gone: Option<Instant>,
    /// The window that the step is in, and whether another one is in front.
    window: Option<OpenWindow>,
    place: Whereabouts,
    /// How many events belong to the step, once it is done. Kept, because the
    /// control may move or go away with the click.
    done: Option<usize>,
    /// When something without an event showed that it is done.
    seen: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whereabouts {
    Here,
    /// In another window of the same app, such as a dialog that has opened.
    OtherWindow,
    /// In another app. What they do there has nothing to do with the step.
    Away,
}

impl Follow {
    /// `at` is the spot that was pointed out, if the step has one, `window` is
    /// where it is, and `times` says how often the same step was shown in a
    /// row, counting this one.
    pub fn new(
        step: &Move,
        at: Option<Point>,
        control: Option<&Element>,
        window: Option<OpenWindow>,
        times: u32,
        now: Instant,
    ) -> Self {
        let sign = match step {
            Move::Click { button, count, .. } => Sign::Click {
                button: *button,
                count: *count,
            },
            Move::Drag { .. } => Sign::Drag,
            Move::Scroll { .. } => Sign::Scroll,
            Move::PressKeys(_) => Sign::Keys,
            Move::TypeText(_) => Sign::Text,
            Move::OpenApp(name) => Sign::App(name.clone()),
            Move::FocusWindow(title) => Sign::Window(title.clone()),
        };
        let around = |at: Point| Rect::new(at.x - REACH, at.y - REACH, 2.0 * REACH, 2.0 * REACH);
        Self {
            sign,
            control: control.cloned(),
            area: control.map(|control| control.bounds).or(at.map(around)),
            times,
            since: now,
            focused: control
                .is_some_and(|control| control.focused)
                .then_some(now),
            gone: None,
            window,
            place: Whereabouts::Here,
            done: None,
            seen: None,
        }
    }

    /// What became of the control and the window. Call after
    /// [`look`](Self::look): a click is judged by where the control was before
    /// it.
    pub fn keep_up(&mut self, glance: &Glance, now: Instant) {
        if let Some(before) = &self.control {
            match glance
                .controls
                .iter()
                .find(|control| control.id == before.id)
            {
                Some(control) => {
                    self.gone = None;
                    let in_sight = control.bounds.width >= 1.0 && control.bounds.height >= 1.0;
                    let place = in_sight.then_some(control.bounds);
                    if self.shows_that_it_was_done(before, control)
                        || self.sign == Sign::Scroll && place != self.area
                    {
                        self.seen = Some(now);
                    }
                    self.area = place;
                    self.focused = control.focused.then(|| self.focused.unwrap_or(now));
                    self.control = Some(control.clone());
                }
                None => {
                    self.gone.get_or_insert(now);
                }
            }
        }

        let Some(front) = &glance.front else {
            return;
        };
        let has_come = match &self.sign {
            Sign::App(name) => is_app(front, name),
            Sign::Window(title) => is_called(front, title),
            _ => {
                let window = self.window.get_or_insert_with(|| front.clone());
                self.place = if front.app != window.app {
                    Whereabouts::Away
                } else if front.id != window.id {
                    Whereabouts::OtherWindow
                } else {
                    Whereabouts::Here
                };
                return;
            }
        };
        if has_come {
            self.seen.get_or_insert(now);
        }
    }

    /// Touchpads, touch screens and tools for dictation do things without a
    /// click or a key that anyone is told about. The control itself shows it.
    fn shows_that_it_was_done(&self, before: &Element, now: &Element) -> bool {
        match self.sign {
            Sign::Click {
                button: MouseButton::Left,
                count: 1,
            } => before.on != now.on || takes_text(now) && now.focused && !before.focused,
            Sign::Text => before.value != now.value,
            _ => false,
        }
    }

    /// Judges what the user did since the last look at the screen.
    pub fn look(&mut self, input: &[UserEvent], now: Instant) -> Option<Followed> {
        self.done = self
            .completed_by(input)
            .or(self.done)
            .filter(|done| *done <= input.len());
        let last = input.last();
        let quiet = last.map(|event| now.saturating_duration_since(event.at));
        // Nothing is over while a button is held.
        if last.is_some_and(|event| matches!(event.input, UserInput::ButtonDown { .. }))
            && quiet.is_some_and(|quiet| quiet < HELD_TOO_LONG)
        {
            return None;
        }

        if let Some(done) = self.done {
            // Whoever clicks on has finished typing.
            let still_typing = self.sign == Sign::Text && done == input.len();
            let wait = if still_typing { THINKING } else { SETTLED };
            return quiet
                .is_none_or(|quiet| quiet >= wait)
                .then_some(Followed::Did(done));
        }
        if let Some(seen) = self.seen {
            let quiet = quiet.unwrap_or(Duration::MAX);
            let wait = if self.sign == Sign::Text {
                THINKING
            } else {
                SETTLED
            };
            let over = now.saturating_duration_since(seen).min(quiet) >= wait;
            return over.then_some(Followed::Did(input.len()));
        }

        if self.place == Whereabouts::Away {
            return None;
        }
        let strays = || input.iter().filter(|event| self.is_something_else(event));
        // A spot without a control does not move along when the page does.
        let has_moved = self.control.is_none()
            && self.area.is_some()
            && strays().any(|event| event.input == UserInput::Wheel);
        let is_lost = self.gone.is_some() || has_moved || self.place == Whereabouts::OtherWindow;
        let patience = if is_lost { THINKING } else { DETOUR } * self.times.clamp(1, MOST_PATIENCE);
        let since = strays().next_back().map(|event| event.at).max(self.gone)?;
        (now.saturating_duration_since(since) >= patience
            && quiet.is_none_or(|quiet| quiet >= THINKING))
        .then_some(Followed::Else)
    }

    /// The screen was looked at and shows nothing new. Waits on, without
    /// looking again for the same reason.
    pub fn wait_on(&mut self, now: Instant) {
        self.since = now;
        self.done = None;
        if self.gone.take().is_some() {
            // The app has built it anew, and only the place is left of it.
            self.control = None;
        }
    }

    /// How many of the events belong to the step, if they complete it.
    fn completed_by(&self, input: &[UserEvent]) -> Option<usize> {
        match &self.sign {
            Sign::Click { button, count } => self
                .clicked(input, *button, *count)
                .or_else(|| self.pressed_a_key(input)),
            Sign::Drag => dragged(input),
            Sign::Scroll => run(input, |event| {
                event.input == UserInput::Wheel || is_key(event)
            }),
            Sign::Keys => run(input, |event| {
                !event.in_our_window && matches!(event.input, UserInput::KeyDown { .. })
            }),
            Sign::Text => run(input, is_key),
            Sign::App(_) | Sign::Window(_) => None,
        }
    }

    /// Counts also if the system says that it went to one of our windows: a Mac
    /// names the app that had the keyboard before the click.
    fn clicked(&self, input: &[UserEvent], button: MouseButton, count: u8) -> Option<usize> {
        let area = self.area?;
        let mut clicks = 0;
        let mut down = false;
        for (index, event) in input.iter().enumerate() {
            match event.input {
                UserInput::ButtonDown {
                    button: Some(pressed),
                    at,
                } if pressed == button && area.contains(at) => down = true,
                UserInput::ButtonDown { .. } => (down, clicks) = (false, 0),
                UserInput::ButtonUp { at, .. } if down => {
                    down = false;
                    // Let go somewhere else, a click does nothing.
                    clicks = if area.contains(at) { clicks + 1 } else { 0 };
                    if clicks == count {
                        return Some(index + 1);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// What Enter or the space bar do for people who use no mouse.
    fn pressed_a_key(&self, input: &[UserEvent]) -> Option<usize> {
        let focused = self.focused?;
        let first = input
            .iter()
            .position(|event| is_key(event) && event.at > focused)?;
        Some(first + 1)
    }

    /// Whether this shows that the user is doing something else.
    fn is_something_else(&self, event: &UserEvent) -> bool {
        let counts = match event.input {
            UserInput::KeyDown { .. } | UserInput::ButtonDown { .. } => true,
            // Looking for something that is still there.
            UserInput::Wheel => self.control.is_none() || self.gone.is_some(),
            UserInput::KeyUp { .. } | UserInput::ButtonUp { .. } | UserInput::PointerMoved(_) => {
                false
            }
        };
        counts && !event.in_our_window && event.at >= self.since
    }
}

/// Whether a step does not have to be shown, because the user was faster than
/// the model: they have gone through a form with the Tab key, for example.
/// `planned` is the control as the model saw it.
pub(crate) fn is_done(step: &Move, planned: Option<&Element>, now: &Element) -> bool {
    match step {
        Move::Click {
            button: MouseButton::Left,
            count: 1,
            ..
        } => takes_text(now) && now.focused || planned.is_some_and(|before| before.on != now.on),
        Move::TypeText(_) => {
            now.value.is_some() && planned.is_some_and(|before| before.value != now.value)
        }
        _ => false,
    }
}

/// Clicking it is only for giving it the keyboard.
fn takes_text(element: &Element) -> bool {
    ["text field", "document"].contains(&element.role)
}

/// Escape gets people out of things. It types and scrolls nothing.
fn is_key(event: &UserEvent) -> bool {
    !event.in_our_window && event.input == UserInput::KeyDown { escape: false }
}

/// Everything up to the last of these before the next click.
fn run(input: &[UserEvent], counts: impl Fn(&UserEvent) -> bool) -> Option<usize> {
    let first = input.iter().position(&counts)?;
    let end = input
        .iter()
        .skip(first)
        .position(|event| matches!(event.input, UserInput::ButtonDown { .. }))
        .map_or(input.len(), |next| first + next);
    let last = input.iter().take(end).rposition(counts)?;
    Some(last + 1)
}

fn dragged(input: &[UserEvent]) -> Option<usize> {
    let mut start: Option<Point> = None;
    for (index, event) in input.iter().enumerate() {
        match (event.input, start) {
            (UserInput::ButtonDown { at, .. }, _) => start = Some(at),
            (UserInput::ButtonUp { at, .. }, Some(from)) => {
                if (at.x - from.x).hypot(at.y - from.y) > REACH {
                    return Some(index + 1);
                }
                start = None;
            }
            _ => {}
        }
    }
    None
}

/// Whether the first text has all the words of the second, one after the other.
/// "Password reset" does not have the word "Word".
fn has_words(text: &str, words: &str) -> bool {
    let plain = |text: &str| -> String {
        text.to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .fold(" ".to_owned(), |plain, word| plain + word + " ")
    };
    let words = plain(words);
    !words.trim().is_empty() && plain(text).contains(&words)
}

fn is_called(window: &OpenWindow, title: &str) -> bool {
    has_words(&window.title, title) || has_words(&window.app, title)
}

/// Whether a window belongs to the app that is meant. Windows knows some of
/// them by other names than people do, but they put their own at the end of
/// the title: "WINWORD" shows "Letter - Word".
fn is_app(window: &OpenWindow, name: &str) -> bool {
    let title = window.title.replace(['–', '—'], "-");
    let end = title.rsplit(" - ").next().unwrap_or_default();
    [window.app.as_str(), end]
        .into_iter()
        .any(|known| has_words(known, name) || has_words(name, known))
}

#[cfg(test)]
mod tests {
    use sky_platform::WindowId;

    use super::*;

    const LEFT: Option<MouseButton> = Some(MouseButton::Left);
    const RIGHT: Option<MouseButton> = Some(MouseButton::Right);
    const KEY: UserInput = UserInput::KeyDown { escape: false };
    const KEY_UP: UserInput = UserInput::KeyUp { escape: false };
    const ESCAPE: UserInput = UserInput::KeyDown { escape: true };
    const WHEEL: UserInput = UserInput::Wheel;
    /// Inside the button, beside it, and far away.
    const IN: (f64, f64) = (120.0, 110.0);
    const BESIDE: (f64, f64) = (300.0, 110.0);

    fn button(id: u32) -> Element {
        Element {
            id,
            role: "button",
            label: "Save".into(),
            value: None,
            bounds: Rect::new(100.0, 100.0, 80.0, 20.0),
            enabled: true,
            focused: false,
            on: None,
            secure: false,
        }
    }

    fn click(button: MouseButton, count: u8) -> Move {
        Move::Click {
            at: Point::new(140.0, 110.0),
            element: None,
            button,
            count,
        }
    }

    fn down(button: Option<MouseButton>, (x, y): (f64, f64)) -> UserInput {
        UserInput::ButtonDown {
            button,
            at: Point::new(x, y),
        }
    }

    fn up(button: Option<MouseButton>, (x, y): (f64, f64)) -> UserInput {
        UserInput::ButtonUp {
            button,
            at: Point::new(x, y),
        }
    }

    fn window(id: u64, app: &str, title: &str) -> OpenWindow {
        OpenWindow {
            id: WindowId(id),
            app: app.into(),
            title: title.into(),
        }
    }

    /// Something that happens while a step is shown, by milliseconds.
    enum Then {
        Input(UserInput),
        /// The same, in one of our own windows.
        Ours(UserInput),
        /// The control is like this from now on, or gone.
        Control(Option<Element>),
        Front(OpenWindow),
    }
    use Then::{Control, Front, Input, Ours};

    /// Plays what happens in steps of 50 ms, and returns the first verdict and
    /// when it came.
    fn follow(step: &Move, times: u32, events: Vec<(u64, Then)>) -> Option<(u64, Followed)> {
        follow_from(step, Some(button(1)), times, events)
    }

    fn follow_from(
        step: &Move,
        control: Option<Element>,
        times: u32,
        events: Vec<(u64, Then)>,
    ) -> Option<(u64, Followed)> {
        let start = Instant::now();
        let at = Some(Point::new(140.0, 110.0));
        let word = window(1, "Word", "Letter");
        let mut follow = Follow::new(step, at, control.as_ref(), Some(word.clone()), times, start);
        let mut glance = Glance {
            controls: control.into_iter().collect(),
            front: Some(word),
        };
        let mut events = events.into_iter().peekable();
        let mut input = Vec::new();
        for ms in (0..60_000).step_by(50) {
            let now = start + Duration::from_millis(ms);
            while let Some((_, then)) = events.next_if(|(when, _)| *when <= ms) {
                let mut happens = |what, in_our_window| {
                    input.push(UserEvent {
                        input: what,
                        in_our_window,
                        at: now,
                    });
                };
                match then {
                    Input(what) => happens(what, false),
                    Ours(what) => happens(what, true),
                    Control(control) => glance.controls = control.into_iter().collect(),
                    Front(front) => glance.front = Some(front),
                }
            }
            if let Some(verdict) = follow.look(&input, now) {
                return Some((ms, verdict));
            }
            follow.keep_up(&glance, now);
        }
        None
    }

    #[test]
    fn clicks_are_noticed_by_where_they_are() {
        use Followed::{Did, Else};
        let single = click(MouseButton::Left, 1);
        let double = click(MouseButton::Left, 2);
        let right = click(MouseButton::Right, 1);
        for (name, step, events, verdict) in [
            (
                "a click on it",
                &single,
                vec![(100, Input(down(LEFT, IN))), (200, Input(up(LEFT, IN)))],
                Some((900, Did(2))),
            ),
            (
                "a Mac says that it went to our bar",
                &single,
                vec![(100, Ours(down(LEFT, IN))), (200, Ours(up(LEFT, IN)))],
                Some((900, Did(2))),
            ),
            (
                "a click beside it, while it is still there",
                &single,
                vec![
                    (100, Input(down(LEFT, BESIDE))),
                    (200, Input(up(LEFT, BESIDE))),
                ],
                Some((8100, Else)),
            ),
            (
                "a click in our own window",
                &single,
                vec![
                    (100, Ours(down(LEFT, BESIDE))),
                    (200, Ours(up(LEFT, BESIDE))),
                ],
                None,
            ),
            (
                "the other button",
                &single,
                vec![(100, Input(down(RIGHT, IN))), (200, Input(up(RIGHT, IN)))],
                Some((8100, Else)),
            ),
            (
                "the right button when it is wanted",
                &right,
                vec![(100, Input(down(RIGHT, IN))), (200, Input(up(RIGHT, IN)))],
                Some((900, Did(2))),
            ),
            (
                "two clicks, however slow",
                &double,
                vec![
                    (100, Input(down(LEFT, IN))),
                    (150, Input(up(LEFT, IN))),
                    (900, Input(down(LEFT, IN))),
                    (950, Input(up(LEFT, IN))),
                ],
                Some((1650, Did(4))),
            ),
            (
                "one click where two are wanted",
                &double,
                vec![(100, Input(down(LEFT, IN))), (150, Input(up(LEFT, IN)))],
                Some((8100, Else)),
            ),
            (
                "pressed on it and let go beside it",
                &single,
                vec![(100, Input(down(LEFT, IN))), (200, Input(up(LEFT, BESIDE)))],
                Some((8100, Else)),
            ),
            (
                "held for a while",
                &single,
                vec![(100, Input(down(LEFT, IN))), (4000, Input(up(LEFT, IN)))],
                Some((4700, Did(2))),
            ),
        ] {
            assert_eq!(follow(step, 1, events), verdict, "{name}");
        }
        // Nothing at all, for a minute.
        assert_eq!(follow(&single, 1, Vec::new()), None);
    }

    #[test]
    fn a_control_may_move_or_go_away_with_the_click() {
        use Followed::{Did, Else};
        let step = click(MouseButton::Left, 1);
        let moved = |x| {
            Some(Element {
                bounds: Rect::new(x, 100.0, 80.0, 20.0),
                ..button(1)
            })
        };
        let there = |at| vec![(500, Input(down(LEFT, at))), (550, Input(up(LEFT, at)))];
        let with = |first: Vec<(u64, Then)>, then: Vec<(u64, Then)>| {
            first.into_iter().chain(then).collect::<Vec<_>>()
        };
        for (name, events, verdict) in [
            (
                "a menu that closes with the click",
                with(there(IN), vec![(600, Control(None))]),
                Some((1250, Did(2))),
            ),
            (
                "scrolled, and clicked where it is now",
                with(
                    vec![(100, Input(WHEEL)), (150, Control(moved(280.0)))],
                    there(BESIDE),
                ),
                Some((1250, Did(2 + 1))),
            ),
            (
                "scrolled, and clicked where it was",
                with(
                    vec![(100, Input(WHEEL)), (150, Control(moved(280.0)))],
                    there(IN),
                ),
                Some((8500, Else)),
            ),
            (
                "a menu that closes by itself",
                vec![(1000, Control(None))],
                Some((3500, Else)),
            ),
            (
                "a page that builds it anew",
                vec![(1000, Control(None)), (1400, Control(Some(button(1))))],
                None,
            ),
            (
                "scrolling alone, while it can be followed",
                vec![(100, Input(WHEEL)), (400, Input(WHEEL))],
                None,
            ),
        ] {
            assert_eq!(follow(&step, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn what_goes_on_elsewhere_is_no_step() {
        use Followed::Else;
        let step = click(MouseButton::Left, 1);
        let stray = |at| Input(down(LEFT, at));
        let word = || window(1, "Word", "Letter");
        let chat = || window(2, "Chat", "Ana");
        let dialog = || window(3, "Word", "Save as");
        for (name, events, verdict) in [
            (
                "they answer a message for a while",
                vec![
                    (100, Front(chat())),
                    (200, stray(BESIDE)),
                    (300, Input(up(LEFT, BESIDE))),
                    (400, Input(KEY)),
                ],
                None,
            ),
            (
                "and come back, which begins anew",
                vec![
                    (100, Front(chat())),
                    (200, Input(KEY)),
                    (20_000, Front(word())),
                ],
                Some((20_050, Else)),
            ),
            (
                "a dialog of the same app opens",
                vec![
                    (100, stray(BESIDE)),
                    (150, Input(up(LEFT, BESIDE))),
                    (200, Front(dialog())),
                ],
                Some((2650, Else)),
            ),
        ] {
            assert_eq!(follow(&step, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn people_without_a_mouse_are_noticed_too() {
        use Followed::{Did, Else};
        let step = click(MouseButton::Left, 1);
        let focused = Some(Element {
            focused: true,
            ..button(1)
        });
        let tab = || {
            vec![
                (100, Input(KEY)),
                (150, Input(KEY_UP)),
                (200, Control(focused.clone())),
            ]
        };
        // Tab alone only gets there.
        assert_eq!(follow(&step, 1, tab()), Some((8100, Else)));
        let mut enter = tab();
        enter.extend([(1000, Input(KEY)), (1050, Input(KEY_UP))]);
        assert_eq!(follow(&step, 1, enter), Some((1750, Did(3))));
    }

    #[test]
    fn typing_and_shortcuts_are_noticed_without_the_keys() {
        use Followed::{Did, Else};
        let text = Move::TypeText("Hello".into());
        let keys = Move::PressKeys(vec![sky_platform::Key::Control]);
        let typing = |count: u64, pause: u64| -> Vec<(u64, Then)> {
            (0..count)
                .map(|index| (100 + index * pause, Input(KEY)))
                .collect()
        };
        for (name, step, events, verdict) in [
            (
                "typing, with time to think",
                &text,
                typing(3, 2000),
                Some((6600, Did(3))),
            ),
            (
                "typing, and then a click on something",
                &text,
                {
                    let mut events = typing(3, 200);
                    events.extend([
                        (900, Input(down(LEFT, BESIDE))),
                        (950, Input(up(LEFT, BESIDE))),
                    ]);
                    events
                },
                Some((1650, Did(3))),
            ),
            (
                "typing into our own bar",
                &text,
                vec![(100, Ours(KEY)), (200, Ours(KEY))],
                None,
            ),
            (
                "a shortcut",
                &keys,
                vec![
                    (100, Input(KEY)),
                    (300, Input(KEY)),
                    (400, Input(KEY_UP)),
                    (450, Input(KEY_UP)),
                ],
                Some((1150, Did(2))),
            ),
            (
                "Escape is a key as well",
                &keys,
                vec![(100, Input(ESCAPE))],
                Some((800, Did(1))),
            ),
            (
                "but it types nothing",
                &text,
                vec![(100, Input(ESCAPE))],
                Some((8100, Else)),
            ),
            (
                "a click when keys are wanted",
                &keys,
                vec![(100, Input(down(LEFT, IN))), (150, Input(up(LEFT, IN)))],
                Some((8100, Else)),
            ),
        ] {
            assert_eq!(follow_from(step, None, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn dragging_scrolling_and_opening_are_noticed() {
        use Followed::{Did, Else};
        let point = Point::new(140.0, 110.0);
        let drag = Move::Drag {
            from: point,
            to: Point::new(500.0, 500.0),
        };
        let scroll = Move::Scroll {
            at: Some(point),
            element: None,
            right: 0,
            down: 5,
        };
        let open = Move::OpenApp("Notepad".into());
        let far = (500.0, 480.0);
        let lower = Some(Element {
            bounds: Rect::new(100.0, 40.0, 80.0, 20.0),
            ..button(1)
        });
        for (name, step, events, verdict) in [
            (
                "a drag",
                &drag,
                vec![(100, Input(down(LEFT, IN))), (1500, Input(up(LEFT, far)))],
                Some((2200, Did(2))),
            ),
            (
                "a click is no drag",
                &drag,
                vec![(100, Input(down(LEFT, IN))), (200, Input(up(LEFT, IN)))],
                Some((8100, Else)),
            ),
            (
                "the wheel, until it stands still",
                &scroll,
                vec![
                    (100, Input(WHEEL)),
                    (600, Input(WHEEL)),
                    (900, Input(WHEEL)),
                ],
                Some((1600, Did(3))),
            ),
            (
                "a touchpad that tells nobody",
                &scroll,
                vec![(500, Control(lower))],
                Some((1200, Did(0))),
            ),
            (
                "an app, however it was opened",
                &open,
                vec![
                    (100, Input(KEY)),
                    (200, Input(KEY)),
                    (900, Front(window(2, "notepad", "Untitled"))),
                ],
                Some((1600, Did(2))),
            ),
        ] {
            assert_eq!(follow(step, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn a_control_shows_what_no_event_tells() {
        use Followed::{Did, Else};
        let single = click(MouseButton::Left, 1);
        let double = click(MouseButton::Left, 2);
        let text = Move::TypeText("Hello".into());
        let field = |focused, value: &str| Element {
            role: "text field",
            focused,
            value: Some(value.into()),
            ..button(1)
        };
        let off = Element {
            on: Some(false),
            ..button(1)
        };
        let on = Element {
            on: Some(true),
            ..button(1)
        };
        for (name, step, first, events, verdict) in [
            (
                "a tap on a box that is ticked now",
                &single,
                &off,
                vec![(1000, Control(Some(on.clone())))],
                Some((1700, Did(0))),
            ),
            (
                "the first half of a double click chooses it",
                &double,
                &off,
                vec![
                    (100, Input(down(LEFT, IN))),
                    (150, Input(up(LEFT, IN))),
                    (200, Control(Some(on.clone()))),
                ],
                Some((8100, Else)),
            ),
            (
                "a field that has the keyboard now",
                &single,
                &field(false, ""),
                vec![(1000, Control(Some(field(true, ""))))],
                Some((1700, Did(0))),
            ),
            (
                "words that were dictated, with a pause",
                &text,
                &field(true, ""),
                vec![
                    (1000, Control(Some(field(true, "Hel")))),
                    (3000, Control(Some(field(true, "Hello")))),
                ],
                Some((5500, Did(0))),
            ),
        ] {
            assert_eq!(
                follow_from(step, Some(first.clone()), 1, events),
                verdict,
                "{name}"
            );
        }
    }

    #[test]
    fn what_the_user_has_done_already_need_not_be_shown() {
        let single = click(MouseButton::Left, 1);
        let double = click(MouseButton::Left, 2);
        let text = Move::TypeText("Ana".into());
        let field = |focused, value: Option<&str>| Element {
            role: "text field",
            focused,
            value: value.map(str::to_owned),
            ..button(1)
        };
        let ticked = |on| Element {
            on: Some(on),
            ..button(1)
        };
        for (name, step, planned, now, done) in [
            (
                "a full field",
                &text,
                field(false, None),
                field(false, Some("Ana")),
                true,
            ),
            (
                "an empty one",
                &text,
                field(false, None),
                field(true, None),
                false,
            ),
            // It was that way when the model saw it.
            (
                "one to change",
                &text,
                field(false, Some("Bob")),
                field(false, Some("Bob")),
                false,
            ),
            (
                "a field with the keyboard",
                &single,
                field(false, None),
                field(true, None),
                true,
            ),
            (
                "opening something in it",
                &double,
                field(false, None),
                field(true, None),
                false,
            ),
            ("a ticked box", &single, ticked(false), ticked(true), true),
            (
                "an untouched one",
                &single,
                ticked(true),
                ticked(true),
                false,
            ),
            ("a button", &single, button(1), button(1), false),
        ] {
            assert_eq!(is_done(step, Some(&planned), &now), done, "{name}");
        }
        // A control that the model has not seen, from a menu.
        assert!(!is_done(&single, None, &ticked(true)));
        assert!(!is_done(&text, None, &field(false, Some("Ana"))));
    }

    #[test]
    fn the_same_step_again_is_waited_for_longer() {
        let step = click(MouseButton::Left, 1);
        let stray = || {
            vec![
                (100, Input(down(LEFT, BESIDE))),
                (150, Input(up(LEFT, BESIDE))),
            ]
        };
        for (times, ms) in [(1, 8100), (2, 16_100), (4, 32_100), (9, 32_100)] {
            assert_eq!(
                follow(&step, times, stray()),
                Some((ms, Followed::Else)),
                "{times}"
            );
        }
    }

    #[test]
    fn what_was_looked_into_is_not_looked_into_again() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let step = click(MouseButton::Left, 1);
        let mut follow = Follow::new(&step, None, Some(&button(1)), None, 1, start);
        follow.keep_up(&Glance::default(), at(100));
        assert_eq!(follow.look(&[], at(2700)), Some(Followed::Else));
        // The same picture as before: the page has only built it anew.
        follow.wait_on(at(2700));
        follow.keep_up(&Glance::default(), at(2800));
        assert_eq!(follow.look(&[], at(30_000)), None);
        // It can still be clicked where it was.
        let input = [down(LEFT, IN), up(LEFT, IN)].map(|input| UserEvent {
            input,
            in_our_window: false,
            at: at(31_000),
        });
        assert_eq!(follow.look(&input, at(31_700)), Some(Followed::Did(2)));
    }

    #[test]
    fn apps_are_found_as_people_call_them() {
        for (app, title, name, found) in [
            ("notepad", "Untitled - Notepad", "Notepad", true),
            ("WINWORD", "Letter - Word", "Word", true),
            ("WINWORD", "Letter - Word", "Microsoft Word", true),
            ("chrome", "Weather - Google Chrome", "Chrome", true),
            ("chrome", "", "Google Chrome", true),
            ("Safari", "", "safari", true),
            ("ApplicationFrameHost", "Settings", "Settings", true),
            ("explorer", "Documents", "Word", false),
            // A page about it, and a word that only contains it.
            (
                "chrome",
                "Word for beginners - Google Chrome",
                "Word",
                false,
            ),
            ("chrome", "Password reset - Google Chrome", "Word", false),
            ("Mail", "", "", false),
            ("Mail", "Inbox", "", false),
        ] {
            assert_eq!(
                is_app(&window(1, app, title), name),
                found,
                "{title} {name}"
            );
        }
        for (app, title, wanted, found) in [
            (
                "chrome",
                "Weather in Delhi - Google Chrome",
                "weather in delhi",
                true,
            ),
            ("Mail", "Inbox", "Mail", true),
            ("chrome", "Password reset", "Word", false),
        ] {
            assert_eq!(is_called(&window(1, app, title), wanted), found, "{wanted}");
        }
    }
}
