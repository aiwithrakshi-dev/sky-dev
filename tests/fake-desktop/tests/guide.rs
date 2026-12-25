//! Whole guides on the fake desktop: Sky-Dev shows the steps, and a pretend
//! user does them.
//!
//! Time jumps to whatever comes next, so nobody waits for the pauses that tell
//! when a step is over.

// A crash is how a test fails.
#![allow(clippy::unwrap_used)]

use std::{sync::Arc, time::Duration};

use serde_json::json;
use sky_core::{Agent, Caution, Event, Mode, Outcome, Session, Settings};
use sky_fake_desktop::{
    Answers, FakePerson, MailApp, Script, ScriptedDecider, ScriptedPlanner, call, together,
};
use sky_platform::{UserEvent, UserInput};
use tokio::time::{Instant, sleep};

const PATIENCE: Duration = Duration::from_secs(600);

struct Guide {
    planner: Arc<ScriptedPlanner>,
    decider: Arc<ScriptedDecider>,
    user: User,
    settings: Settings,
}

/// The mail app, and someone who sits in front of it.
#[derive(Clone)]
struct User {
    mail: Arc<MailApp>,
    person: Arc<FakePerson>,
    session: Arc<Session>,
}

impl User {
    fn does(&self, input: Vec<UserInput>) {
        for input in input {
            self.session.notice(UserEvent {
                input,
                in_our_window: false,
                at: Instant::now().into_std(),
            });
        }
    }

    fn clicks(&self, control: &str) {
        self.does(self.mail.is_clicked(control));
    }

    fn types(&self, text: &str) {
        self.does(self.mail.is_typed_into(text));
    }

    /// Does one thing after the other, each time a step is shown.
    fn does_in_turn(&self, actions: Vec<fn(&Self)>) {
        let user = self.clone();
        let mut actions = actions.into_iter();
        self.person.when_it_is_their_turn(move || {
            if let Some(action) = actions.next() {
                action(&user);
            }
        });
    }
}

impl Guide {
    fn new(answers: Answers, script: impl IntoIterator<Item = Script>) -> Self {
        Self {
            planner: Arc::new(ScriptedPlanner::new(script)),
            decider: Arc::new(ScriptedDecider::new(Some("fine"))),
            user: User {
                mail: Arc::default(),
                person: Arc::new(FakePerson::new(answers)),
                session: Arc::default(),
            },
            settings: Settings {
                planner_model: "planner".into(),
                decider_model: "decider".into(),
                most_steps: 40,
                most_time: Duration::from_secs(3600),
                time_to_confirm: Duration::from_secs(30),
                patience: PATIENCE,
                caution: Caution::Never,
            },
        }
    }

    async fn run(&self) -> Outcome {
        let agent = Agent {
            planner: self.planner.clone(),
            decider: self.decider.clone(),
            desktop: self.user.mail.clone(),
            person: self.user.person.clone(),
            mode: Mode::Guide,
            settings: self.settings.clone(),
        };
        let outcome = agent
            .run("Show me how to write to Sam", &self.user.session)
            .await;
        // Whatever happened, Sky-Dev itself did nothing.
        assert!(self.user.mail.moves().is_empty());
        outcome
    }

    /// What the user was shown, in order. A step that was shown again is there
    /// twice.
    fn shown(&self) -> Vec<String> {
        let shown = self.user.mail.shown();
        shown.into_iter().map(|report| report.description).collect()
    }

    fn requests(&self) -> usize {
        self.planner.requests().len()
    }
}

fn done() -> Script {
    call("done", json!({ "summary": "x" }))
}

fn click(control: &str) -> Script {
    call("click", json!({ "element_id": format!("${control}") }))
}

fn finished() -> Outcome {
    Outcome::Finished("x".to_owned())
}

#[tokio::test(start_paused = true)]
async fn a_question_is_answered_in_one_reply() {
    let guide = Guide::new(
        Answers::Never,
        [together(vec![
            (
                "annotate",
                json!({ "element_id": "$Sync", "text": "Fetches new mail" }),
            ),
            (
                "annotate",
                json!({ "element_id": "$More", "shape": "circle" }),
            ),
            ("done", json!({ "summary": "x" })),
        ])],
    );
    guide.user.mail.point_at(Some("Sync"));
    assert_eq!(guide.run().await, finished());
    assert_eq!((guide.requests(), guide.user.mail.looks()), (1, 1));
    // The answer stays on the screen, for the user to look at.
    assert_eq!(
        guide.user.mail.drawn(),
        ["Note: Fetches new mail", "Point out the button “More”"]
    );
    assert!(!guide.user.person.events().contains(&Event::YourTurn));
    // "This" means what they point at.
    let (news, _) = guide.planner.news(0);
    let pointer = "Their pointer is at 150,90 on display 1, on control 3.";
    assert!(news.contains(pointer), "{news}");
    let system = &guide.planner.requests()[0].system;
    assert!(system.contains("This is a guide"));
}

#[tokio::test(start_paused = true)]
async fn the_user_does_every_step_themselves() {
    let guide = Guide::new(
        Answers::Never,
        [
            click("New message"),
            call(
                "type_text",
                json!({ "element_id": "$To", "text": "sam@example.com" }),
            ),
            call("type_text", json!({ "element_id": "$Message" })),
            click("Send"),
            done(),
        ],
    );
    guide.user.does_in_turn(vec![
        |user| user.clicks("New message"),
        |user| {
            user.clicks("To");
            user.types("sam@example.com");
        },
        |user| {
            user.clicks("Message");
            user.types("See you at 5");
        },
        |user| user.clicks("Send"),
    ]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(
        guide.user.mail.sent(),
        [("sam@example.com".to_owned(), "See you at 5".to_owned())]
    );
    assert_eq!(
        guide.shown(),
        [
            "Click the button “New message”",
            "Type “sam@example.com” into the text field “To”",
            "Type into the text field “Message”",
            "Click the button “Send”",
        ]
    );
    assert!(guide.planner.news(1).0.contains("The person did this step"));
    // Nothing is left on the screen, and nobody was asked for permission: the
    // user is the one who does it. They were told to be careful.
    assert!(guide.user.mail.drawn().is_empty());
    assert!(guide.user.person.confirmations().is_empty());
    let shown = guide.user.mail.shown();
    let careful: Vec<_> = shown.iter().map(|report| report.would_ask).collect();
    assert_eq!(careful[..3], [None; 3]);
    assert!(careful[3].unwrap().contains("send"));
}

#[tokio::test(start_paused = true)]
async fn several_steps_of_one_reply_need_no_model_in_between() {
    let form = || {
        together(vec![
            ("type_text", json!({ "element_id": "$To", "text": "Sam" })),
            (
                "type_text",
                json!({ "element_id": "$Message", "text": "Hi" }),
            ),
            ("click", json!({ "element_id": "$Send" })),
        ])
    };
    let guide = Guide::new(Answers::Never, [form(), done()]);
    guide.user.clicks("New message");
    guide.user.does_in_turn(vec![
        |user| {
            user.clicks("To");
            user.types("Sam");
        },
        |user| {
            user.clicks("Message");
            user.types("Hi");
        },
        |user| user.clicks("Send"),
    ]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.user.mail.sent().len(), 1);
    assert_eq!((guide.requests(), guide.shown().len()), (2, 3));

    // Someone who fills in the whole form at once is not asked for each field.
    let guide = Guide::new(Answers::Never, [form(), done()]);
    guide.user.clicks("New message");
    guide.user.does_in_turn(vec![
        |user| {
            user.clicks("To");
            user.types("Sam");
            user.does(user.mail.is_tabbed_to("Message"));
            user.types("Hi");
        },
        |user| user.clicks("Send"),
    ]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.user.mail.sent().len(), 1);
    assert_eq!(
        guide.shown(),
        [
            "Type “Sam” into the text field “To”",
            "Click the button “Send”"
        ]
    );
    let (news, _) = guide.planner.news(1);
    assert!(news.contains("has already done this step"), "{news}");
}

#[tokio::test(start_paused = true)]
async fn what_an_earlier_step_brings_up_is_found_by_its_name() {
    let print = |label: &str| {
        together(vec![
            ("click", json!({ "element_id": "$More" })),
            ("click", json!({ "label": label })),
        ])
    };
    let guide = Guide::new(Answers::Never, [print("Print…"), done()]);
    guide
        .user
        .does_in_turn(vec![|user| user.clicks("More"), |user| {
            user.clicks("Print... Ctrl+P")
        }]);
    assert_eq!(guide.run().await, finished());
    assert!(guide.user.mail.printed());
    assert_eq!(guide.requests(), 2);

    // Something with another name may do something else.
    let guide = Guide::new(Answers::Never, [print("Print all"), done()]);
    guide.user.does_in_turn(vec![|user| user.clicks("More")]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.shown(), ["Click the button “More”"]);
    let (news, _) = guide.planner.news(1);
    assert!(news.contains("called \"Print all\""), "{news}");
}

#[tokio::test(start_paused = true)]
async fn the_model_is_only_asked_when_something_else_has_happened() {
    // They press something else, and it opens the new message.
    let guide = Guide::new(
        Answers::Never,
        [
            together(vec![
                ("click", json!({ "element_id": "$Sync" })),
                ("click", json!({ "element_id": "$More" })),
            ]),
            done(),
        ],
    );
    guide
        .user
        .does_in_turn(vec![|user| user.clicks("New message")]);
    assert_eq!(guide.run().await, finished());
    // The rest of the reply was planned for another screen.
    assert_eq!(guide.shown(), ["Click the button “Sync”"]);
    let (news, pictures) = guide.planner.news(1);
    assert!(
        news.contains("cannot tell whether it was this step"),
        "{news}"
    );
    assert!(news.contains("a step before it"), "{news}");
    assert_eq!(pictures, 1);

    // They press something that changes nothing. Sky-Dev looks once and waits
    // on, without a word to the model.
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    let user = guide.user.clone();
    guide.user.does_in_turn(vec![|user| user.clicks("Sync")]);
    let later = tokio::spawn(async move {
        sleep(Duration::from_secs(60)).await;
        let state = (user.mail.looks(), user.mail.drawn());
        user.clicks("More");
        state
    });
    assert_eq!(guide.run().await, finished());
    assert_eq!(
        later.await.unwrap(),
        (2, vec!["Click the button “More”".to_owned()])
    );
    assert_eq!((guide.requests(), guide.shown().len()), (2, 1));
}

#[tokio::test(start_paused = true)]
async fn other_apps_are_nobodys_business() {
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    let user = guide.user.clone();
    guide.user.does_in_turn(vec![|user| {
        // They answer a message, for a few minutes.
        user.mail.is_left_for(Some("Chat"));
        user.types("On my way");
    }]);
    let later = tokio::spawn(async move {
        sleep(Duration::from_secs(300)).await;
        let looks = user.mail.looks();
        user.types("See you");
        user.mail.is_left_for(None);
        sleep(Duration::from_secs(60)).await;
        user.clicks("More");
        looks
    });
    assert_eq!(guide.run().await, finished());
    // No picture was taken while the chat was in front, and none was sent.
    assert_eq!(later.await.unwrap(), 1);
    assert_eq!(guide.requests(), 2);
}

#[tokio::test(start_paused = true)]
async fn the_user_can_say_that_a_step_is_done() {
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    let user = guide.user.clone();
    tokio::spawn(async move {
        sleep(Duration::from_secs(20)).await;
        user.session.did_it(Instant::now().into_std());
    });
    assert_eq!(guide.run().await, finished());
    let (news, _) = guide.planner.news(1);
    assert!(news.contains("says that this step is done"), "{news}");
}

#[tokio::test(start_paused = true)]
async fn new_words_end_a_step_at_once() {
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    let user = guide.user.clone();
    guide.user.does_in_turn(vec![|user| {
        user.session.instruct("Where is it?".to_owned());
    }]);
    assert_eq!(guide.run().await, finished());
    let (news, _) = guide.planner.news(1);
    assert!(news.contains("has just said something new"), "{news}");
    assert!(news.contains("The person says: Where is it?"), "{news}");
    assert!(user.mail.drawn().is_empty());
}

#[tokio::test(start_paused = true)]
async fn nothing_is_drawn_or_noticed_during_a_pause() {
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    let user = guide.user.clone();
    guide.user.does_in_turn(vec![|user| user.session.pause()]);
    let later = tokio::spawn(async move {
        sleep(Duration::from_secs(30)).await;
        // Something private, which changes nothing that can be seen.
        user.clicks("Sync");
        let during = (user.mail.drawn(), user.mail.looks());
        user.session.resume();
        sleep(Duration::from_secs(1)).await;
        let after = (user.mail.drawn(), user.mail.looks());
        user.clicks("More");
        (during, after)
    });
    assert_eq!(guide.run().await, finished());
    let more = "Click the button “More”".to_owned();
    // Then the step is shown again, after one look at what is there now.
    assert_eq!(
        later.await.unwrap(),
        ((Vec::new(), 1), (vec![more.clone()], 2))
    );
    assert_eq!(guide.shown(), [more.clone(), more]);
    assert_eq!(guide.requests(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_guide_ends_when_nobody_is_there() {
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    assert_eq!(guide.run().await, Outcome::NobodyThere(PATIENCE));
    assert_eq!(guide.requests(), 1);

    // Someone who only moves the mouse is still reading.
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    let user = guide.user.clone();
    tokio::spawn(async move {
        for _ in 0..4 {
            sleep(PATIENCE / 2).await;
            let at = sky_platform::Point::new(5.0, 5.0);
            user.does(vec![UserInput::PointerMoved(at)]);
        }
        user.clicks("Sync");
    });
    assert_eq!(guide.run().await, finished());
}

#[tokio::test(start_paused = true)]
async fn saying_it_again_is_right_as_long_as_it_takes() {
    // Each time the user opens or closes the menu instead.
    let guide = Guide::new(
        Answers::Never,
        (0..5).map(|_| click("Sync")).chain([done()]),
    );
    guide.user.does_in_turn(vec![
        |user| user.clicks("New message"),
        |user| user.clicks("Send"),
        |user| user.clicks("New message"),
        |user| user.clicks("Send"),
        |user| user.clicks("Sync"),
    ]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.shown(), ["Click the button “Sync”"; 5]);
}

#[tokio::test(start_paused = true)]
async fn a_guide_warns_whatever_the_settings_say() {
    let guide = |caution, answer, control: &str| {
        let mut guide = Guide::new(Answers::Never, [click(control), done()]);
        guide.settings.caution = caution;
        guide.decider = Arc::new(ScriptedDecider::new(answer));
        let user = guide.user.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(20)).await;
            user.session.did_it(Instant::now().into_std());
        });
        guide
    };
    for caution in [Caution::Always, Caution::Dangerous, Caution::Never] {
        let guide = guide(caution, Some("careful"), "Delete all mail");
        assert_eq!(guide.run().await, finished());
        let shown = guide.user.mail.shown();
        assert_eq!(shown.len(), 1);
        assert!(shown[0].would_ask.unwrap().contains("delete"));
        // The rules know it, so no model is asked.
        assert!(guide.decider.questions().is_empty());
        assert!(guide.user.person.confirmations().is_empty());
    }

    // The rules do not know this one. It is shown at once, and a warning comes
    // later if the Decider clearly has doubts.
    for (answer, warnings) in [
        (Some("fine"), vec![false]),
        (Some("careful"), vec![false, true]),
        (None, vec![false]),
    ] {
        let guide = guide(Caution::Always, answer, "Sync");
        assert_eq!(guide.run().await, finished());
        let shown = guide.user.mail.shown();
        let warned: Vec<_> = shown.iter().map(|step| step.would_ask.is_some()).collect();
        assert_eq!(warned, warnings, "{answer:?}");
        let questions = guide.decider.questions();
        assert!(questions[0].facts.contains("Click the button “Sync”"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_common_trick_is_only_shown_after_a_yes() {
    for (answers, steps) in [(Answers::No, 0), (Answers::Never, 0), (Answers::Yes, 1)] {
        let guide = Guide::new(
            answers,
            [call("open_app", json!({ "name": "PowerShell" })), done()],
        );
        let user = guide.user.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(120)).await;
            user.session.did_it(Instant::now().into_std());
        });
        assert_eq!(guide.run().await, finished());
        assert_eq!(guide.shown().len(), steps, "{answers:?}");
        let questions = guide.user.person.confirmations().clone();
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].step, "Open PowerShell");
        assert!(questions[0].only_shows);
        let (news, _) = guide.planner.news(1);
        assert_eq!(news.contains("did not allow"), steps == 0, "{news}");
    }
}

#[tokio::test(start_paused = true)]
async fn passwords_are_nobodys_business_but_the_users() {
    // A model that was fooled into dictating one.
    let guide = Guide::new(
        Answers::Never,
        [
            call(
                "type_text",
                json!({ "element_id": "$Password", "text": "hunter2" }),
            ),
            done(),
        ],
    );
    guide.user.does_in_turn(vec![|user| {
        user.clicks("Password");
        user.types("secret");
    }]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.user.mail.password(), "secret");
    let shown = guide.user.mail.shown();
    assert!(shown[0].for_the_user);
    assert_eq!(
        shown[0].description,
        "Type your own password or code into the text field “Password”"
    );
    // What they typed is not in the list that the model gets afterwards.
    let (news, _) = guide.planner.news(1);
    assert!(!news.contains("secret"), "{news}");
}

#[tokio::test(start_paused = true)]
async fn a_guide_waits_while_the_system_hides_the_screen() {
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    guide.user.does_in_turn(vec![|user| {
        user.clicks("More");
        user.mail.is_hidden_for(20);
    }]);
    assert_eq!(guide.run().await, finished());

    // Not for ever.
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    guide.user.does_in_turn(vec![|user| {
        user.clicks("More");
        user.mail.is_hidden_for(1000);
    }]);
    assert!(matches!(guide.run().await, Outcome::ScreenFailed(_)));
    // And not at the beginning, where it would only hide the mistake.
    let guide = Guide::new(Answers::Never, [done()]);
    guide.user.mail.is_hidden_for(1);
    assert!(matches!(guide.run().await, Outcome::ScreenFailed(_)));
}

#[tokio::test]
async fn stopping_ends_a_guide_at_once() {
    let guide = Arc::new(Guide::new(Answers::Never, [click("Sync")]));
    let running = {
        let guide = guide.clone();
        tokio::spawn(async move { guide.run().await })
    };
    while !guide.user.person.events().contains(&Event::YourTurn) {
        guide.user.person.noticed.notified().await;
    }
    sleep(Duration::from_millis(50)).await;
    let start = Instant::now();
    guide.user.session.stop();
    assert_eq!(running.await.unwrap(), Outcome::Stopped);
    assert!(start.elapsed() < Duration::from_millis(100));
}
