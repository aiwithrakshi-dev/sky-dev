//! Whole guides on the fake desktop: Sky-Dev shows the steps, and a pretend
//! user does them.
//!
//! Time jumps to whatever comes next, so nobody waits for the pauses that tell
//! when a step is over.

// A crash is how a test fails.
#![allow(clippy::unwrap_used)]

use std::{sync::Arc, time::Duration};

use serde_json::json;
use sky_core::{Agent, Asks, Caution, Event, Manner, Mode, Outcome, Pace, Session, Settings};
use sky_fake_desktop::{
    Answers, FakePerson, MailApp, Script, ScriptedDecider, ScriptedPlanner, call, meanwhile,
    together,
};
use sky_platform::{MouseButton, Point, UserEvent, UserInput};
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

    /// Goes to another app with Alt and Tab, or comes back from it.
    fn goes_to(&self, app: Option<&str>) {
        self.does(self.mail.is_left_for(app));
    }

    /// Does something once a minute has passed.
    fn does_later(&self, action: fn(&Self)) {
        let user = self.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(60)).await;
            action(&user);
        });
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
                asks: Asks::default(),
                pace: Pace::Normal,
                instructions: String::new(),
                manner: Manner::default(),
                only_app: None,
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
    // Or pointed at when they said it, wherever it is by now.
    let moved = Guide::new(Answers::Never, [done()]);
    moved.user.mail.point_at(Some("More"));
    let sync = sky_platform::Point::new(300.0, 180.0);
    moved.user.session.pointed_at(Some(sync));
    assert_eq!(moved.run().await, finished());
    assert!(moved.planner.news(0).0.contains(pointer));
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
    // Nobody looks for a second step that was never there.
    let numbers: Vec<_> = guide
        .user
        .mail
        .shown()
        .iter()
        .map(|step| step.number)
        .collect();
    assert_eq!(numbers, [1, 2]);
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
    /// Its name, the model's reply, and what the user does to complete it.
    type Case = (&'static str, Script, fn(&User));
    let steps: Vec<Case> = vec![
        ("a click", click("More"), |user| user.clicks("More")),
        (
            "typing",
            call("type_text", json!({ "element_id": "$To", "text": "Sam" })),
            |user| {
                user.clicks("To");
                user.types("Sam");
            },
        ),
        (
            "typing what only they know",
            call("type_text", json!({})),
            |user| user.types("Sam"),
        ),
        (
            "a shortcut",
            call("press_keys", json!({ "keys": "ctrl+s" })),
            |user| user.types("s"),
        ),
        (
            "scrolling",
            call(
                "scroll",
                json!({ "element_id": "$More", "direction": "down", "steps": 3 }),
            ),
            |user| user.does(vec![UserInput::Wheel]),
        ),
        (
            "opening an app",
            call("open_app", json!({ "name": "Notepad" })),
            |user| user.goes_to(Some("Notepad")),
        ),
    ];
    for (name, step, is_done) in steps {
        let guide = Guide::new(Answers::Never, [step, done()]);
        guide.user.clicks("New message");
        let user = guide.user.clone();
        guide.user.does_in_turn(vec![|user| {
            // They answer a message, for a few minutes.
            user.goes_to(Some("Chat"));
            user.types("On my way");
            user.does(vec![UserInput::Wheel]);
        }]);
        let later = tokio::spawn(async move {
            sleep(Duration::from_secs(300)).await;
            let looks = user.mail.looks();
            user.types("See you");
            user.goes_to(None);
            sleep(Duration::from_secs(60)).await;
            is_done(&user);
            looks
        });
        assert_eq!(guide.run().await, finished(), "{name}");
        // No picture was taken while the chat was in front, and nothing about
        // it was sent.
        assert_eq!(later.await.unwrap(), 1, "{name}");
        assert_eq!(guide.requests(), 2, "{name}");
        let (news, _) = guide.planner.news(1);
        assert!(news.contains("The person did this step"), "{name}: {news}");
        assert!(!news.contains("Chat"), "{name}: {news}");
        assert!(!guide.user.session.is_elsewhere());
    }
}

#[tokio::test(start_paused = true)]
async fn nor_are_they_while_the_model_plans() {
    // The user goes to a chat while the model thinks, and the model makes a
    // mistake. Nobody looks before they are back.
    let guide = Guide::new(Answers::Never, []);
    let user = guide.user.clone();
    let user_again = guide.user.clone();
    let guide = Guide {
        planner: Arc::new(ScriptedPlanner::new([
            meanwhile(
                move || user.goes_to(Some("Chat")),
                call("click", json!({ "label": "Nothing like this" })),
            ),
            // The same while it plans a place in a picture.
            meanwhile(
                move || user_again.goes_to(Some("Chat")),
                call("click", json!({ "x": 150, "y": 90 })),
            ),
            done(),
        ])),
        ..guide
    };
    guide.user.does_later(|user| user.goes_to(None));
    let user = guide.user.clone();
    tokio::spawn(async move {
        sleep(Duration::from_secs(90)).await;
        user.goes_to(None);
        sleep(Duration::from_secs(30)).await;
        user.clicks("Sync");
    });
    assert_eq!(guide.run().await, finished());
    assert!(guide.user.person.events().contains(&Event::Away));
    for request in 0..guide.requests() {
        let (news, _) = guide.planner.news(request);
        assert!(!news.contains("Chat"), "{news}");
    }
    assert_eq!(guide.shown(), ["Click the button “Sync”"]);
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[tokio::test(start_paused = true)]
async fn nobody_looks_at_the_app_that_they_went_to() {
    let nothing = || call("click", json!({ "label": "Nothing like this" }));
    for (name, script) in [
        ("the model waits", call("wait", json!({ "seconds": 10 }))),
        // Nobody answers this question.
        (
            "a question",
            call("open_app", json!({ "name": "PowerShell" })),
        ),
        ("a name that is looked for", nothing()),
        (
            "only words",
            call("annotate", json!({ "text": "One moment." })),
        ),
    ] {
        let guide = Guide::new(Answers::Never, [script, done()]);
        let user = guide.user.clone();
        let later = tokio::spawn(async move {
            sleep(ms(5)).await;
            user.goes_to(Some("Bank"));
            user.types("4821");
            sleep(ms(90_000)).await;
            let looks = user.mail.looks();
            user.goes_to(None);
            looks
        });
        assert_eq!(guide.run().await, finished(), "{name}");
        // It may have looked for the name before they were gone.
        assert!(later.await.unwrap() <= 2, "{name}");
        assert_eq!(guide.requests(), 2, "{name}");
        let (news, _) = guide.planner.news(1);
        assert!(!news.contains("Bank"), "{name}: {news}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_click_into_the_card_is_not_the_way_back() {
    // They pause while the model plans, go to the bank and click the agent there. Or
    // they do not pause, and click into the card to see what goes on.
    for pauses in [true, false] {
        let guide = Guide::new(Answers::Never, []);
        let user = guide.user.clone();
        let guide = Guide {
            planner: Arc::new(ScriptedPlanner::new([
                meanwhile(
                    move || {
                        if pauses {
                            user.session.pause();
                        }
                        user.goes_to(Some("Bank"));
                    },
                    call("annotate", json!({ "text": "One moment." })),
                ),
                done(),
            ])),
            ..guide
        };
        let user = guide.user.clone();
        let later = tokio::spawn(async move {
            sleep(ms(60_000)).await;
            // The card floats above the bank's window.
            user.mail.card_has_keyboard(true);
            user.session.resume();
            sleep(ms(60_000)).await;
            let there = (user.mail.looks(), user.session.is_elsewhere());
            // It may also be the right app that is behind the card.
            user.goes_to(None);
            there
        });
        assert_eq!(guide.run().await, finished());
        assert_eq!(later.await.unwrap(), (1, true));
        assert!(!guide.planner.news(1).0.contains("Bank"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_finger_makes_no_click_that_anyone_is_told_of() {
    let guide = Guide::new(Answers::Never, []);
    let user = guide.user.clone();
    let guide = Guide {
        planner: Arc::new(ScriptedPlanner::new([
            click("Sync"),
            meanwhile(
                move || {
                    let now = Instant::now().into_std() + ms(400);
                    user.mail.is_left_with_a_finger("Bank", now);
                },
                call("annotate", json!({ "text": "One moment." })),
            ),
            done(),
        ])),
        ..guide
    };
    guide.user.does_in_turn(vec![|user| user.clicks("Sync")]);
    guide.user.does_later(|user| user.goes_to(None));
    assert_eq!(guide.run().await, finished());
    assert!(guide.user.person.events().contains(&Event::Away));
    assert!(!guide.planner.news(2).0.contains("Bank"));
}

/// How somebody goes to another app, as far as anyone is told of it.
type Way = fn(&User, &str);

const WAYS: [(&str, Way); 4] = [
    ("with Alt and Tab", |user, app| user.goes_to(Some(app))),
    ("with a click on the taskbar", |user, app| {
        user.clicks("nothing");
        let _ = user.mail.is_left_for(Some(app));
    }),
    ("with a finger", |user, app| {
        let now = Instant::now().into_std() + ms(400);
        user.mail.is_left_with_a_finger(app, now);
    }),
    ("with a swipe to another desktop", |user, app| {
        user.mail.is_left_with_a_swipe(Some(app));
    }),
];

/// A click that reaches whatever lies over the app there.
fn click_over(place: Point) -> Vec<UserInput> {
    let button = Some(MouseButton::Left);
    vec![
        UserInput::ButtonDown { button, at: place },
        UserInput::ButtonUp { button, at: place },
    ]
}

/// In the field "Message", which is 400 wide.
const IN_THE_MESSAGE: Point = Point::new(450.0, 420.0);

/// Whether anything of an app is in what the model got.
fn has_seen(guide: &Guide, app: &str) -> bool {
    (0..guide.requests()).any(|request| guide.planner.news(request).0.contains(app))
}

#[tokio::test(start_paused = true)]
async fn a_step_that_comes_while_they_are_elsewhere_waits_for_them() {
    let steps = || {
        [
            click("More"),
            call("press_keys", json!({ "keys": "ctrl+s" })),
            call("type_text", json!({})),
            call("scroll", json!({ "direction": "down", "steps": 3 })),
        ]
    };
    for (way, goes) in WAYS {
        for (index, step) in steps().into_iter().enumerate() {
            let guide = Guide::new(Answers::Never, []);
            let user = guide.user.clone();
            let guide = Guide {
                planner: Arc::new(ScriptedPlanner::new([
                    click("Sync"),
                    meanwhile(
                        move || {
                            goes(&user, "Bank");
                            tokio::spawn(async move {
                                // They read, and then they write a code there.
                                sleep(ms(10_000)).await;
                                user.clicks("nothing");
                                user.types("4821");
                                sleep(ms(60_000)).await;
                                let looks = user.mail.looks();
                                assert_eq!(looks, 2, "it looked at the bank");
                                user.mail.is_left_with_a_swipe(None);
                                user.goes_to(None);
                                sleep(ms(5000)).await;
                                user.clicks("More");
                                user.types("Sam");
                                user.does(vec![UserInput::Wheel]);
                            });
                        },
                        step,
                    ),
                    done(),
                ])),
                ..guide
            };
            guide.user.does_in_turn(vec![|user| user.clicks("Sync")]);
            assert_eq!(guide.run().await, finished(), "{way}, {index}");
            assert!(!has_seen(&guide, "Bank"), "{way}, {index}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn what_they_did_early_did_not_lead_them_away() {
    for (way, goes) in WAYS {
        let guide = Guide::new(Answers::Never, []);
        let user = guide.user.clone();
        let guide = Guide {
            planner: Arc::new(ScriptedPlanner::new([
                click("Sync"),
                meanwhile(
                    move || {
                        tokio::spawn(async move {
                            sleep(ms(1000)).await;
                            // The next step, which nobody has shown to them.
                            user.clicks("New message");
                            sleep(ms(1500)).await;
                            goes(&user, "Bank");
                            sleep(ms(90_000)).await;
                            user.mail.is_left_with_a_swipe(None);
                            user.goes_to(None);
                            sleep(ms(5000)).await;
                            user.clicks("New message");
                        });
                    },
                    click("New message"),
                ),
                done(),
            ])),
            ..guide
        };
        guide.user.does_in_turn(vec![|user| user.clicks("Sync")]);
        assert_eq!(guide.run().await, finished(), "{way}");
        assert!(!has_seen(&guide, "Bank"), "{way}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_answer_says_nothing_about_the_app_behind_the_card() {
    // Which Sam? They look it up in a chat, and answer from there.
    for says_so in [false, true] {
        let ask = call("ask_user", json!({ "question": "Which Sam?" }));
        let guide = Guide::new(Answers::Yes, [ask, done()]);
        let user = guide.user.clone();
        let asked = guide.user.clone();
        guide.user.person.when_asked(move || {
            asked.goes_to(Some("Chat"));
            asked.types("sam");
        });
        let later = tokio::spawn(async move {
            sleep(ms(60_000)).await;
            let there = (user.mail.looks(), user.session.is_elsewhere());
            if says_so {
                // They press "Go on here".
                user.session.did_it(Instant::now().into_std());
            } else {
                user.goes_to(None);
            }
            there
        });
        assert_eq!(guide.run().await, finished());
        assert_eq!(later.await.unwrap(), (1, true));
        assert!(guide.user.person.events().contains(&Event::Away));
        assert_eq!(has_seen(&guide, "Chat"), says_so);
        assert!(guide.planner.news(1).0.contains("To Sam"));
    }
}

#[tokio::test(start_paused = true)]
async fn whoever_has_signed_in_somewhere_goes_on_there() {
    // It opened for that, and "I have done it" means the same as "I did it".
    let ask = json!({ "question": "Please sign in.", "private": true });
    let guide = Guide::new(Answers::Yes, [call("ask_user", ask), done()]);
    let user = guide.user.clone();
    guide
        .user
        .person
        .when_asked(move || user.goes_to(Some("Browser")));
    assert_eq!(guide.run().await, finished());
    assert!(has_seen(&guide, "Browser"));
    assert!(!guide.user.person.events().contains(&Event::Away));
}

#[tokio::test(start_paused = true)]
async fn the_taskbar_is_not_the_way_back_to_a_folder() {
    // It belongs to the same program, and so does the desktop. The bank is still
    // on the display.
    for title in ["", "Program Manager"] {
        let guide = Guide::new(Answers::Never, []);
        let user = guide.user.clone();
        let guide = Guide {
            planner: Arc::new(ScriptedPlanner::new([
                click("Sync"),
                meanwhile(
                    move || {
                        user.goes_to(Some("Bank"));
                        tokio::spawn(async move {
                            sleep(ms(30_000)).await;
                            user.clicks("nothing");
                            user.mail.is_in("explorer", title);
                            sleep(ms(30_000)).await;
                            assert_eq!(user.mail.looks(), 2, "it looked at the bank");
                            user.mail.is_in("explorer", "Downloads");
                        });
                    },
                    call("annotate", json!({ "text": "One moment." })),
                ),
                done(),
            ])),
            ..guide
        };
        guide.user.mail.is_in("explorer", "Downloads");
        guide.user.does_in_turn(vec![|user| user.clicks("Sync")]);
        assert_eq!(guide.run().await, finished(), "{title}");
        assert!(guide.user.person.events().contains(&Event::Away));
    }
}

#[tokio::test(start_paused = true)]
async fn a_step_in_the_start_menu_leads_into_an_app() {
    const KEYS: &str = if cfg!(target_os = "macos") {
        "cmd+space"
    } else {
        "win"
    };
    const MENU: &str = if cfg!(target_os = "macos") {
        "Spotlight"
    } else {
        "SearchHost"
    };
    let guide = Guide::new(
        Answers::Never,
        [
            call("press_keys", json!({ "keys": KEYS })),
            call("type_text", json!({ "text": "calculator" })),
            call("annotate", json!({ "text": "There it is." })),
            click("Sync"),
            done(),
        ],
    );
    guide.user.does_in_turn(vec![
        |user| {
            let user = user.clone();
            tokio::spawn(async move {
                sleep(ms(500)).await;
                user.goes_to(Some(MENU));
            });
        },
        |user| {
            // With Enter at the end. The menu closes by itself.
            user.types("calculator");
            let user = user.clone();
            tokio::spawn(async move {
                sleep(ms(600)).await;
                user.mail.is_in("CalculatorApp", "Calculator");
            });
        },
        |user| user.clicks("Sync"),
    ]);
    assert_eq!(guide.run().await, finished());
    assert!(has_seen(&guide, "CalculatorApp"));
    assert!(!guide.user.person.events().contains(&Event::Away));
}

#[tokio::test(start_paused = true)]
async fn a_dialog_of_another_program_may_close_again() {
    // The last one is a question of macOS itself, which no list of windows has.
    for (app, title) in [
        ("PrintDialog", "Print"),
        ("Some helper", "Print"),
        ("CoreServicesUIAgent", ""),
    ] {
        let guide = Guide::new(Answers::Never, [click("More"), click("Sync"), done()]);
        guide
            .user
            .does_in_turn(vec![|user| user.clicks("More"), |user| {
                let user = user.clone();
                tokio::spawn(async move {
                    sleep(ms(8000)).await;
                    // They do not want it after all, and press Escape.
                    user.does(vec![UserInput::KeyDown {
                        escape: true,
                        switches: false,
                    }]);
                    user.mail.is_loaded_again();
                    let _ = user.mail.is_left_for(None);
                });
            }]);
        let user = guide.user.clone();
        tokio::spawn(async move {
            sleep(ms(300)).await;
            user.mail.is_in(app, title);
        });
        assert_eq!(guide.run().await, finished(), "{app}");
        assert!(guide.planner.news(2).0.contains("cannot tell"), "{app}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_click_on_a_notification_does_not_belong_to_the_step_before() {
    type Step = (fn() -> Script, fn(&User));
    let steps: [Step; 2] = [
        (
            || call("type_text", json!({ "element_id": "$Message" })),
            |user| {
                user.clicks("Message");
                user.types("Dear Sam");
            },
        ),
        (
            || {
                let down = json!({ "element_id": "$Message", "direction": "down", "steps": 3 });
                call("scroll", down)
            },
            |user| user.does(vec![UserInput::Wheel]),
        ),
    ];
    for (step, does) in steps {
        // It was only an icon beside the clock, or is open already.
        for app in ["Telegram", "Chat"] {
            let guide = Guide::new(Answers::Never, []);
            let user = guide.user.clone();
            let guide = Guide {
                planner: Arc::new(ScriptedPlanner::new([
                    step(),
                    meanwhile(
                        move || {
                            tokio::spawn(async move {
                                sleep(ms(1000)).await;
                                user.does(click_over(IN_THE_MESSAGE));
                                sleep(ms(300)).await;
                                let _ = user.mail.is_left_for(Some(app));
                                sleep(ms(60_000)).await;
                                assert_eq!(user.mail.looks(), 2, "it looked at {app}");
                                user.goes_to(None);
                            });
                        },
                        call("wait", json!({ "seconds": 3 })),
                    ),
                    done(),
                ])),
                ..guide
            };
            guide.user.clicks("New message");
            guide.user.does_in_turn(vec![does]);
            assert_eq!(guide.run().await, finished(), "{app}");
            assert!(!has_seen(&guide, app), "{app}");
            assert!(guide.user.person.events().contains(&Event::Away));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn nor_is_it_the_step_itself() {
    let guide = Guide::new(Answers::Never, [click("Message"), done()]);
    guide.user.clicks("New message");
    guide.user.does_in_turn(vec![|user| {
        let user = user.clone();
        tokio::spawn(async move {
            sleep(ms(1000)).await;
            user.does(click_over(IN_THE_MESSAGE));
            sleep(ms(300)).await;
            let _ = user.mail.is_left_for(Some("Chat"));
            sleep(ms(60_000)).await;
            user.goes_to(None);
            sleep(ms(3000)).await;
            user.clicks("Message");
        });
    }]);
    assert_eq!(guide.run().await, finished());
    assert!(!has_seen(&guide, "Chat"));
    assert!(guide.user.person.events().contains(&Event::Away));
}

#[tokio::test(start_paused = true)]
async fn a_window_that_a_step_closes_is_not_waited_for() {
    // "How do I close this?" Nobody has gone to another desktop.
    for delay in [0, 1500] {
        for (app, title) in [("Welcome", "Welcome"), ("explorer", "Program Manager")] {
            let steps = [click("Sync"), call("wait", json!({ "seconds": 3 })), done()];
            let guide = Guide::new(Answers::Never, steps);
            let user = guide.user.clone();
            tokio::spawn(async move {
                sleep(ms(5000)).await;
                user.clicks("Sync");
                sleep(ms(delay)).await;
                user.mail.is_closed_over(app, title);
            });
            assert_eq!(guide.run().await, finished(), "{app}, {delay}");
            let events = guide.user.person.events();
            assert!(!events.contains(&Event::Away), "{app}, {delay}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn an_app_may_wait_for_a_permission_of_the_system() {
    // "Do you want to allow this app to make changes?" Nothing can be seen then,
    // no window is in front, and the password is somewhere in a drawer.
    let guide = Guide::new(Answers::Never, [click("Sync"), click("More"), done()]);
    let user = guide.user.clone();
    tokio::spawn(async move {
        sleep(ms(5000)).await;
        user.clicks("Sync");
        user.mail.is_hidden_for(200);
        user.mail.card_has_keyboard(true);
        sleep(ms(60_000)).await;
        user.mail.card_has_keyboard(false);
        let _ = user.mail.is_left_for(Some("Setup"));
        sleep(ms(20_000)).await;
        user.clicks("More");
    });
    assert_eq!(guide.run().await, finished());
    assert!(has_seen(&guide, "Setup"));
    assert!(!guide.user.person.events().contains(&Event::Away));
}

#[tokio::test(start_paused = true)]
async fn a_chat_is_not_on_the_way_to_an_app() {
    let steps = [call("open_app", json!({ "name": "Notepad" })), done()];
    let guide = Guide::new(Answers::Never, steps);
    let user = guide.user.clone();
    let there = tokio::spawn(async move {
        // It was only an icon beside the clock, so its window is a new one.
        sleep(ms(5000)).await;
        user.clicks("nothing");
        let _ = user.mail.is_left_for(Some("Telegram"));
        sleep(ms(2000)).await;
        user.types("On my way");
        sleep(ms(30_000)).await;
        let there = (user.mail.looks(), user.session.is_elsewhere());
        user.goes_to(Some("Notepad"));
        there
    });
    assert_eq!(guide.run().await, finished());
    assert_eq!(there.await.unwrap(), (1, true));
    assert!(guide.user.person.events().contains(&Event::Away));
    assert!(guide.planner.news(1).0.contains("The person did this step"));
}

#[tokio::test(start_paused = true)]
async fn a_question_about_a_password_is_over_once_a_step_was_done() {
    // The field for it is still there.
    let private = "Please choose a password and type it on the page.";
    let guide = Guide::new(
        Answers::Yes,
        [
            call("ask_user", json!({ "question": private, "private": true })),
            click("New message"),
            click("Sync"),
            call("ask_user", json!({ "question": "Which Sam?" })),
            done(),
        ],
    );
    guide
        .user
        .does_in_turn(vec![|user| user.clicks("New message"), |user| {
            user.clicks("Sync");
        }]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.user.person.handed_over(), [private]);
    assert!(guide.planner.news(4).0.contains("To Sam"));
}

#[tokio::test(start_paused = true)]
async fn one_press_is_enough_to_go_on_elsewhere() {
    let sync = json!({ "element_id": "$Sync" });
    let first = || {
        together(vec![
            ("click", sync.clone()),
            ("click", json!({ "label": "Close" })),
        ])
    };
    // While a step waits for them, and while the next one is looked for.
    for (does_it, steps) in [(false, 1), (true, 1)] {
        let guide = Guide::new(Answers::Never, [first(), done()]);
        let user = guide.user.clone();
        tokio::spawn(async move {
            sleep(ms(5000)).await;
            if does_it {
                user.clicks("Sync");
                sleep(ms(1500)).await;
            }
            user.goes_to(Some("Chat"));
            sleep(ms(20_000)).await;
            user.session.did_it(Instant::now().into_std());
        });
        assert_eq!(guide.run().await, finished(), "{does_it}");
        assert_eq!(guide.requests(), 2, "{does_it}");
        // The rest of that plan is not for this app.
        assert_eq!(guide.shown().len(), steps, "{does_it}");
        assert!(has_seen(&guide, "Chat"), "{does_it}");
    }
}

#[tokio::test(start_paused = true)]
async fn after_a_pause_they_hear_again_that_it_waits() {
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    let user = guide.user.clone();
    tokio::spawn(async move {
        sleep(ms(5000)).await;
        user.goes_to(Some("Chat"));
        sleep(ms(5000)).await;
        user.session.pause();
        sleep(ms(60_000)).await;
        user.session.resume();
        sleep(ms(5000)).await;
        user.goes_to(None);
        sleep(ms(5000)).await;
        user.clicks("Sync");
    });
    assert_eq!(guide.run().await, finished());
    let mut events = guide.user.person.events().clone();
    events.retain(|event| [Event::YourTurn, Event::Away, Event::Back].contains(event));
    let (turn, away) = (Event::YourTurn, Event::Away);
    assert_eq!(
        events,
        [turn.clone(), away.clone(), turn, away, Event::Back]
    );
}

#[tokio::test(start_paused = true)]
async fn a_finger_right_after_a_step_is_noticed() {
    let guide = Guide::new(
        Answers::Never,
        [click("Sync"), call("wait", json!({ "seconds": 5 })), done()],
    );
    guide.user.does_in_turn(vec![|user| {
        user.clicks("Sync");
        let user = user.clone();
        tokio::spawn(async move {
            // The step was taken for done a moment before.
            sleep(ms(850)).await;
            let now = Instant::now().into_std();
            user.mail.is_left_with_a_finger("Bank", now);
        });
    }]);
    guide.user.does_later(|user| user.goes_to(None));
    assert_eq!(guide.run().await, finished());
    assert!(!has_seen(&guide, "Bank"));
}

#[tokio::test(start_paused = true)]
async fn whoever_is_still_writing_is_not_interrupted() {
    let guide = Guide::new(Answers::Never, []);
    let user = guide.user.clone();
    let guide = Guide {
        planner: Arc::new(ScriptedPlanner::new([
            call("type_text", json!({ "element_id": "$To", "text": "Sam" })),
            meanwhile(
                move || {
                    user.does(user.mail.is_tabbed_to("Message"));
                    user.types("Hi");
                    tokio::spawn(async move {
                        for word in [" Sam,", " are", " you", " there?"] {
                            sleep(ms(1500)).await;
                            user.types(word);
                        }
                    });
                },
                call(
                    "type_text",
                    json!({ "element_id": "$Message", "text": "Hi Sam" }),
                ),
            ),
            done(),
        ])),
        ..guide
    };
    guide.user.clicks("New message");
    guide.user.does_in_turn(vec![|user| {
        user.clicks("To");
        user.types("Sam");
    }]);
    assert_eq!(guide.run().await, finished());
    let (news, _) = guide.planner.news(2);
    assert!(news.contains("has already done this step"), "{news}");
    assert!(news.contains("Hi Sam, are you there?"), "{news}");
}

#[tokio::test(start_paused = true)]
async fn a_step_says_that_it_waits_for_them_to_come_back() {
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    guide.user.does_in_turn(vec![|user| {
        let user = user.clone();
        tokio::spawn(async move {
            // On the way through the taskbar, for a moment.
            user.goes_to(Some("explorer"));
            sleep(ms(500)).await;
            user.goes_to(None);
            sleep(ms(5000)).await;
            user.goes_to(Some("Chat"));
            sleep(ms(5000)).await;
            user.goes_to(None);
            sleep(ms(5000)).await;
            user.clicks("More");
        });
    }]);
    assert_eq!(guide.run().await, finished());
    let told: Vec<_> = guide
        .user
        .person
        .events()
        .iter()
        .filter(|event| [Event::Away, Event::Back].contains(event))
        .cloned()
        .collect();
    assert_eq!(told, [Event::Away, Event::Back]);
    assert!(!has_seen(&guide, "Chat"));

    // They want it to go on over there.
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    guide.user.does_in_turn(vec![|user| {
        let user = user.clone();
        tokio::spawn(async move {
            user.goes_to(Some("Chat"));
            sleep(ms(5000)).await;
            user.session.did_it(Instant::now().into_std());
        });
    }]);
    assert_eq!(guide.run().await, finished());
    let (news, _) = guide.planner.news(1);
    assert!(
        news.contains("go on in the app that is in front now"),
        "{news}"
    );
    assert!(news.contains("Chat"), "{news}");
}

#[tokio::test(start_paused = true)]
async fn a_link_that_was_clicked_early_leads_on_all_the_same() {
    let guide = Guide::new(Answers::Never, []);
    let user = guide.user.clone();
    let guide = Guide {
        planner: Arc::new(ScriptedPlanner::new([
            call("type_text", json!({ "element_id": "$To", "text": "Sam" })),
            meanwhile(
                move || {
                    // They write on, and know what comes next.
                    user.types("my");
                    user.clicks("More");
                    let _ = user.mail.is_left_for(Some("Browser"));
                },
                click("More"),
            ),
            done(),
        ])),
        ..guide
    };
    guide.user.clicks("New message");
    guide.user.does_in_turn(vec![|user| {
        user.clicks("To");
        user.types("Sam");
    }]);
    assert_eq!(guide.run().await, finished());
    assert!(guide.planner.news(2).0.contains("did this step"));
    assert!(has_seen(&guide, "Browser"));
}

/// Numbers that are the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len() as u64) as usize]
    }
}

/// Any step that a model could plan for the mail app.
fn any_step(dice: &mut Dice) -> (&'static str, serde_json::Value) {
    let button = dice.pick(&["$Sync", "$More", "$New message", "$Send"]);
    let field = dice.pick(&["$To", "$Message"]);
    match dice.roll(11) {
        0..=2 => ("click", json!({ "element_id": button })),
        3 => ("click", json!({ "label": "Print" })),
        4 | 5 => (
            "type_text",
            json!({ "element_id": field, "text": "Hi Sam" }),
        ),
        6 => ("press_keys", json!({ "keys": "ctrl+s" })),
        7 => ("annotate", json!({ "element_id": "$Sync", "text": "Here" })),
        8 => ("wait", json!({ "seconds": 3 })),
        9 => ("click", json!({ "x": 150, "y": 90 })),
        _ => (
            "scroll",
            json!({ "element_id": "$More", "direction": "down", "steps": 3 }),
        ),
    }
}

/// Does steps early, late, twice or not at all, and goes to their bank in
/// between.
async fn is_restless(user: User, mut dice: Dice) {
    let mut at_the_bank = false;
    loop {
        let least = if at_the_bank { 450 } else { 60 };
        sleep(ms(least + dice.roll(40) * dice.roll(100))).await;
        if at_the_bank {
            match dice.roll(4) {
                0 => user.types("4821"),
                1 => user.clicks(dice.pick(&["nothing", "Sync", "More"])),
                2 => {
                    at_the_bank = false;
                    user.mail.is_left_with_a_swipe(None);
                    user.goes_to(None);
                }
                _ => {}
            }
            continue;
        }
        let shown = user.mail.shown().pop();
        match dice.roll(11) {
            0..=5 => match shown.and_then(|step| Some((step.deed, step.element?.label))) {
                Some((Some(sky_core::Deed::Type), field)) => {
                    user.clicks(&field);
                    user.types("Hi Sam");
                }
                Some((_, control)) => user.clicks(&control),
                None => user.types("s"),
            },
            6 => user.clicks(dice.pick(&["Sync", "nothing", "To", "New message"])),
            7 => user.types("ab"),
            8 => user.does(vec![UserInput::Wheel]),
            9 => {
                // The phone rings.
                user.session.pause();
                sleep(ms(20_000)).await;
                user.session.resume();
            }
            _ => {
                at_the_bank = true;
                dice.pick(&WAYS).1(&user, "Bank");
            }
        }
    }
}

/// A rule for each case would miss one, so some are made up. After a change to
/// what a guide follows, let more of them run.
#[tokio::test(start_paused = true)]
async fn nobody_ever_looks_where_they_went_by_themselves() {
    for seed in 0..40 {
        let mut dice = Dice(seed * 7919 + 17);
        let mut script: Vec<Script> = (0..4)
            .map(|_| {
                let calls = (0..=dice.roll(3)).map(|_| any_step(&mut dice)).collect();
                // Which takes a few seconds.
                meanwhile(|| {}, together(calls))
            })
            .collect();
        script.push(done());
        let mut guide = Guide::new(Answers::Yes, script);
        guide.settings.most_time = Duration::from_secs(300);
        guide.user.clicks("New message");
        let user = tokio::spawn(is_restless(guide.user.clone(), dice));
        let outcome = guide.run().await;
        user.abort();
        assert!(!has_seen(&guide, "Bank"), "{seed}: {outcome:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_form_that_is_filled_in_early_is_not_asked_for() {
    let guide = Guide::new(Answers::Never, []);
    let user = guide.user.clone();
    let guide = Guide {
        planner: Arc::new(ScriptedPlanner::new([
            call("type_text", json!({ "element_id": "$To", "text": "Sam" })),
            meanwhile(
                move || {
                    // Tab, the text, and Tab again: the keyboard has moved on.
                    user.does(user.mail.is_tabbed_to("Message"));
                    user.types("Hi Sam");
                    user.does(user.mail.is_tabbed_to("Send"));
                },
                call(
                    "type_text",
                    json!({ "element_id": "$Message", "text": "Hi Sam" }),
                ),
            ),
            done(),
        ])),
        ..guide
    };
    guide.user.clicks("New message");
    guide.user.does_in_turn(vec![|user| {
        user.clicks("To");
        user.types("Sam");
    }]);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.shown(), ["Type “Sam” into the text field “To”"]);
    let (news, _) = guide.planner.news(2);
    assert!(news.contains("has already done this step"), "{news}");
}

#[tokio::test(start_paused = true)]
async fn a_dialog_that_nobody_wanted_does_not_hold_the_guide_up() {
    let guide = Guide::new(
        Answers::Never,
        [click("New message"), click("More"), done()],
    );
    let start = Instant::now();
    guide
        .user
        .does_in_turn(vec![|user| user.clicks("New message"), |user| {
            // The wrong button. Its dialog has a window of its own.
            user.clicks("Sync");
            let _ = user.mail.is_left_for(Some("Mail"));
        }]);
    assert_eq!(guide.run().await, finished());
    assert!(start.elapsed() < ms(4500), "{:?}", start.elapsed());
    assert!(guide.planner.news(2).0.contains("cannot tell"));
}

#[tokio::test(start_paused = true)]
async fn a_pause_holds_whatever_is_open() {
    for (name, step) in [
        (
            "a question",
            call("ask_user", json!({ "question": "Which Sam?" })),
        ),
        (
            "a password",
            call(
                "ask_user",
                json!({ "question": "Please sign in.", "private": true }),
            ),
        ),
        ("a step", click("Sync")),
        (
            "a common trick",
            call("open_app", json!({ "name": "PowerShell" })),
        ),
    ] {
        let guide = Guide::new(Answers::Never, [step, done()]);
        let user = guide.user.clone();
        let later = tokio::spawn(async move {
            sleep(ms(5000)).await;
            // Longer than a guide waits, and longer than one may take.
            user.session.pause();
            sleep(ms(2 * 3_600_000)).await;
            let was_paused = user.session.is_paused();
            user.session.resume();
            sleep(ms(5000)).await;
            user.session.instruct("The one from work".to_owned());
            was_paused
        });
        assert_eq!(guide.run().await, finished(), "{name}");
        assert!(later.await.unwrap(), "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_app_may_take_its_time_to_open() {
    let open = || ("double_click", json!({ "element_id": "$Sync" }));
    let print = || ("press_keys", json!({ "keys": "ctrl+p" }));
    // Both steps in one reply, or one after the other.
    let together = || vec![together(vec![open(), print()]), done()];
    let apart = || {
        vec![
            call(open().0, open().1),
            call("annotate", json!({ "text": "Word is opening." })),
            call(print().0, print().1),
            done(),
        ]
    };
    for (script, opens_after) in [
        (together(), 400),
        (together(), 1500),
        (together(), 8000),
        (apart(), 400),
        (apart(), 1500),
    ] {
        let guide = Guide::new(Answers::Never, script);
        let user = guide.user.clone();
        tokio::spawn(async move {
            sleep(ms(1000)).await;
            user.clicks("Sync");
            user.clicks("Sync");
            sleep(ms(opens_after)).await;
            // No click and no key brings it.
            let _ = user.mail.is_left_for(Some("WINWORD"));
            sleep(ms(5000)).await;
            user.types("xx");
        });
        let start = Instant::now();
        assert_eq!(guide.run().await, finished(), "{opens_after}");
        assert!(start.elapsed() < ms(20_000), "{opens_after}");
        assert_eq!(guide.shown().last().unwrap(), "Press ctrl+p");
    }

    // They click into it while the model plans.
    let guide = Guide::new(Answers::Never, []);
    let user = guide.user.clone();
    let guide = Guide {
        planner: Arc::new(ScriptedPlanner::new([
            call(open().0, open().1),
            meanwhile(
                move || {
                    let _ = user.mail.is_left_for(Some("WINWORD"));
                    let user = user.clone();
                    tokio::spawn(async move {
                        sleep(ms(1200)).await;
                        user.clicks("nothing");
                    });
                },
                call("wait", json!({ "seconds": 3 })),
            ),
            call(print().0, print().1),
            done(),
        ])),
        ..guide
    };
    guide.user.does_in_turn(vec![
        |user| {
            user.clicks("Sync");
            user.clicks("Sync");
        },
        |user| user.types("xx"),
    ]);
    assert_eq!(guide.run().await, finished());
    assert!(guide.planner.news(2).0.contains("WINWORD"));
}

#[tokio::test(start_paused = true)]
async fn a_step_that_leads_away_is_noticed_however_it_is_done() {
    // Many people click a link twice.
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    let user = guide.user.clone();
    tokio::spawn(async move {
        sleep(ms(1000)).await;
        user.clicks("Sync");
        sleep(ms(150)).await;
        user.clicks("Sync");
        sleep(ms(150)).await;
        let _ = user.mail.is_left_for(Some("Browser"));
    });
    let start = Instant::now();
    assert_eq!(guide.run().await, finished());
    assert!(start.elapsed() < ms(5000));
    assert!(guide.planner.news(1).0.contains("\"Browser\""));

    // Windows shows the Start menu with one program, and what is found in it
    // with another. A Mac has none.
    if cfg!(target_os = "macos") {
        return;
    }
    let guide = Guide::new(
        Answers::Never,
        [
            together(vec![
                ("press_keys", json!({ "keys": "win" })),
                ("type_text", json!({ "text": "bluetooth" })),
                ("press_keys", json!({ "keys": "enter" })),
            ]),
            done(),
        ],
    );
    guide.user.does_in_turn(vec![
        |user| {
            let user = user.clone();
            tokio::spawn(async move {
                sleep(ms(500)).await;
                let mut keys = user.mail.is_left_for(Some("StartMenuExperienceHost"));
                keys.truncate(3);
                user.does(keys);
            });
        },
        |user| {
            let user = user.clone();
            tokio::spawn(async move {
                user.types("b");
                sleep(ms(100)).await;
                let _ = user.mail.is_left_for(Some("SearchHost"));
                for _ in 0..8 {
                    sleep(ms(150)).await;
                    user.types("x");
                }
            });
        },
        |user| user.types("x"),
    ]);
    let start = Instant::now();
    assert_eq!(guide.run().await, finished());
    assert!(start.elapsed() < ms(20_000));
    assert_eq!(guide.shown().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn a_click_over_there_is_not_the_step() {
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
    let user = guide.user.clone();
    let later = tokio::spawn(async move {
        sleep(ms(5000)).await;
        user.goes_to(Some("Chat"));
        sleep(ms(2000)).await;
        // Where the marked button is, behind the chat.
        user.clicks("Sync");
        user.types("On my way");
        sleep(ms(60_000)).await;
        user.goes_to(None);
        sleep(ms(5000)).await;
        let drawn = user.mail.drawn();
        user.clicks("Sync");
        sleep(ms(5000)).await;
        user.clicks("More");
        drawn
    });
    assert_eq!(guide.run().await, finished());
    assert_eq!(later.await.unwrap(), ["Click the button “Sync”"]);
}

#[tokio::test(start_paused = true)]
async fn a_control_that_changes_by_itself_is_no_step_of_the_user() {
    // Everything but Ana.
    let guide = Guide::new(
        Answers::Never,
        [
            together(vec![
                ("click", json!({ "element_id": "$All" })),
                ("click", json!({ "element_id": "$Ana" })),
                ("click", json!({ "element_id": "$Delete all mail" })),
            ]),
            done(),
        ],
    );
    guide.user.mail.lets_choose();
    let does_what_is_shown = |guide: &Guide| {
        let user = guide.user.clone();
        guide.user.person.when_it_is_their_turn(move || {
            let step = user.mail.shown().last().unwrap().clone();
            match step.element {
                Some(control) if step.description.starts_with("Click") => {
                    user.clicks(&control.label);
                }
                Some(control) if step.description.starts_with("Double") => {
                    user.clicks(&control.label);
                    user.clicks(&control.label);
                }
                _ => user.types("16"),
            }
        });
    };
    does_what_is_shown(&guide);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.shown().len(), 3);
    assert_eq!(guide.user.mail.deleted(), ["Bob"]);

    // The box for the size of letters shows another one as soon as something is
    // chosen.
    let guide = Guide::new(
        Answers::Never,
        [
            together(vec![
                ("double_click", json!({ "element_id": "$Sync" })),
                ("type_text", json!({ "element_id": "$To", "text": "16" })),
                ("press_keys", json!({ "keys": "enter" })),
            ]),
            done(),
        ],
    );
    guide.user.clicks("New message");
    guide.user.clicks("To");
    guide.user.types("11");
    does_what_is_shown(&guide);
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.shown().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn a_pause_while_sky_dev_looks_counts() {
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
        .does_in_turn(vec![|user| user.clicks("Sync"), |user| user.clicks("More")]);
    let session = guide.user.session.clone();
    guide.user.mail.when_looked(2, move || session.pause());
    let user = guide.user.clone();
    let later = tokio::spawn(async move {
        sleep(ms(10_000)).await;
        // Something private, in another tab of the same app.
        user.mail.is_loaded_again();
        user.clicks("New message");
        sleep(ms(10_000)).await;
        let during = (user.mail.drawn(), user.mail.looks());
        user.session.resume();
        during
    });
    assert_eq!(guide.run().await, finished());
    assert_eq!(later.await.unwrap(), (Vec::new(), 2));
}

#[tokio::test(start_paused = true)]
async fn what_comes_after_a_step_belongs_to_the_next() {
    let guide = Guide::new(
        Answers::Never,
        [
            together(vec![
                ("open_app", json!({ "name": "Notepad" })),
                ("type_text", json!({ "text": "Hello" })),
            ]),
            done(),
        ],
    );
    let user = guide.user.clone();
    tokio::spawn(async move {
        sleep(ms(3000)).await;
        user.goes_to(Some("Notepad"));
        // They write as soon as it is there.
        sleep(ms(500)).await;
        user.types("Hello");
    });
    let start = Instant::now();
    assert_eq!(guide.run().await, finished());
    assert!(start.elapsed() < ms(10_000));
}

#[tokio::test(start_paused = true)]
async fn the_card_makes_way_once_they_work_in_their_app_again() {
    let guide = Guide::new(Answers::Never, [click("Sync"), click("More"), done()]);
    let user = guide.user.clone();
    guide.user.does_in_turn(vec![
        |user| {
            // A letter in the card, and they think better of it.
            user.session.notice(UserEvent {
                input: UserInput::KeyDown {
                    escape: false,
                    switches: false,
                },
                in_our_window: true,
                at: Instant::now().into_std(),
            });
            assert!(user.session.is_typing_to_us());
            user.clicks("Sync");
            assert!(!user.session.is_typing_to_us());
        },
        |user| user.clicks("More"),
    ]);
    assert_eq!(guide.run().await, finished());
    assert!(!user.session.is_typing_to_us());
}

#[tokio::test(start_paused = true)]
async fn a_step_may_lead_to_another_app_itself() {
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    guide.user.does_in_turn(vec![|user| {
        user.clicks("Sync");
        // Not with Alt and Tab: the click has opened it.
        let _ = user.mail.is_left_for(Some("Browser"));
    }]);
    let start = Instant::now();
    assert_eq!(guide.run().await, finished());
    assert!(start.elapsed() < Duration::from_secs(2));
    let (news, _) = guide.planner.news(1);
    assert!(news.contains("of the app \"Browser\""), "{news}");
}

#[tokio::test(start_paused = true)]
async fn what_was_done_before_i_did_it_is_not_the_next_step() {
    let guide = Guide::new(
        Answers::Never,
        [
            together(vec![
                ("type_text", json!({ "element_id": "$To", "text": "Sam" })),
                (
                    "type_text",
                    json!({ "element_id": "$Message", "text": "Hi" }),
                ),
                ("click", json!({ "element_id": "$Send" })),
            ]),
            done(),
        ],
    );
    guide.user.clicks("New message");
    let user = guide.user.clone();
    guide.user.does_in_turn(vec![
        |user| {
            user.clicks("To");
            user.types("Sam");
        },
        |_| {},
        |user| user.clicks("Send"),
    ]);
    tokio::spawn(async move {
        // Pressed before Sky-Dev has noticed it by itself.
        sleep(Duration::from_millis(600)).await;
        user.session.did_it(Instant::now().into_std());
        sleep(Duration::from_secs(30)).await;
        // The second step is still there.
        assert_eq!(
            user.mail.drawn(),
            ["Type “Hi” into the text field “Message”"]
        );
        user.clicks("Message");
        user.types("Hi");
    });
    assert_eq!(guide.run().await, finished());
    let sent = [("Sam".to_owned(), "Hi".to_owned())];
    assert_eq!(guide.user.mail.sent(), sent);
}

#[tokio::test(start_paused = true)]
async fn a_spot_is_only_named_by_what_is_there() {
    let spot = || call("click", json!({ "x": 150, "y": 90 }));
    // A page is around everything on it, and says nothing about the spot.
    let guide = Guide::new(Answers::Never, [spot(), done()]);
    guide.user.mail.is_covered_by("document", "Sheet");
    guide.user.does_later(|user| user.clicks("Sync"));
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.shown(), ["Click the marked place"]);
    // So the Decider is asked.
    let asked = guide.decider.questions()[0].facts.clone();
    assert!(asked.contains("nobody can tell what is there"), "{asked}");

    // The user has moved on in the picture that the model has seen.
    let guide = Guide::new(Answers::Never, []);
    let user = guide.user.clone();
    let guide = Guide {
        planner: Arc::new(ScriptedPlanner::new([
            meanwhile(move || user.clicks("New message"), spot()),
            done(),
        ])),
        ..guide
    };
    assert_eq!(guide.run().await, finished());
    assert!(guide.shown().is_empty());
    let (news, pictures) = guide.planner.news(1);
    assert!(news.contains("has changed since your picture"), "{news}");
    assert_eq!(pictures, 1);
}

#[tokio::test(start_paused = true)]
async fn a_control_that_was_built_anew_is_marked_again() {
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    guide
        .user
        .does_in_turn(vec![|user| user.mail.is_loaded_again()]);
    guide.user.does_later(|user| user.clicks("More"));
    assert_eq!(guide.run().await, finished());
    let shown = guide.user.mail.shown();
    assert_eq!(shown.len(), 2);
    let numbers: Vec<_> = shown
        .iter()
        .map(|report| report.element.as_ref().unwrap().id)
        .collect();
    assert_ne!(numbers[0], numbers[1]);
    assert_eq!(shown[0].description, shown[1].description);
    // The model has not heard of it.
    assert_eq!(guide.requests(), 2);
}

#[tokio::test(start_paused = true)]
async fn what_the_words_yes_and_allow_are_for_is_looked_into() {
    for control in ["Yes", "Allow"] {
        let mut guide = Guide::new(
            Answers::Never,
            [call("click", json!({ "x": 150, "y": 90 })), done()],
        );
        guide.decider = Arc::new(ScriptedDecider::new(Some("careful")));
        guide.user.mail.is_covered_by("button", control);
        guide
            .user
            .does_later(|user| user.session.did_it(Instant::now().into_std()));
        assert_eq!(guide.run().await, finished());
        let shown = guide.user.mail.shown();
        let warned: Vec<_> = shown.iter().map(|step| step.would_ask.is_some()).collect();
        assert_eq!(warned, [false, true], "{control}");
    }
}

#[tokio::test(start_paused = true)]
async fn pointing_at_a_protection_comes_with_a_warning() {
    let guide = Guide::new(
        Answers::Never,
        [together(vec![
            (
                "annotate",
                json!({ "x": 150, "y": 90, "text": "This turns it off" }),
            ),
            ("done", json!({ "summary": "x" })),
        ])],
    );
    guide
        .user
        .mail
        .is_covered_by("button", "Real-time protection");
    assert_eq!(guide.run().await, finished());
    let shown = guide.user.mail.shown();
    assert!(shown[0].would_ask.unwrap().contains("protects"));
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_used_can_still_be_explained() {
    let guide = Guide::new(
        Answers::Never,
        [together(vec![
            (
                "annotate",
                json!({ "element_id": "$Sync", "text": "Fetches new mail" }),
            ),
            ("done", json!({ "summary": "x" })),
        ])],
    );
    guide.user.mail.is_grey("Sync");
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.requests(), 1);
    assert_eq!(guide.user.mail.drawn(), ["Note: Fetches new mail"]);

    // But nobody is told to click it.
    let guide = Guide::new(Answers::Never, [click("Sync"), done()]);
    guide.user.mail.is_grey("Sync");
    assert_eq!(guide.run().await, finished());
    assert!(guide.shown().is_empty());
    assert!(guide.planner.news(1).0.contains("is disabled"));
}

#[tokio::test(start_paused = true)]
async fn an_answer_may_be_typed_anywhere() {
    for step in [
        call("ask_user", json!({ "question": "Which Sam?" })),
        // A question for permission, to see something that is often a trick.
        call("open_app", json!({ "name": "PowerShell" })),
    ] {
        let guide = Guide::new(Answers::Never, [step, done()]);
        let user = guide.user.clone();
        guide
            .user
            .person
            .when_asked(move || user.session.instruct("The one from work".to_owned()));
        let start = Instant::now();
        assert_eq!(guide.run().await, finished());
        assert!(start.elapsed() < Duration::from_secs(1));
        let (news, _) = guide.planner.news(1);
        assert!(news.contains("has just said something new"), "{news}");
        assert!(
            news.contains("The person says: The one from work"),
            "{news}"
        );
        assert!(!news.contains("did not allow"), "{news}");
    }

    // Nobody waits for an answer for ever.
    let guide = Guide::new(
        Answers::Never,
        [
            call("ask_user", json!({ "question": "Which Sam?" })),
            done(),
        ],
    );
    assert_eq!(guide.run().await, Outcome::NobodyThere(PATIENCE));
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
async fn going_on_after_a_pause_does_not_look_at_another_app() {
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    let user = guide.user.clone();
    guide.user.does_in_turn(vec![|user| {
        user.session.pause();
        user.goes_to(Some("Bank"));
    }]);
    let later = tokio::spawn(async move {
        sleep(Duration::from_secs(30)).await;
        // The agent and its card float above the bank's window.
        user.session.resume();
        sleep(Duration::from_secs(60)).await;
        let looks = (user.mail.looks(), user.session.is_elsewhere());
        user.goes_to(None);
        sleep(Duration::from_secs(5)).await;
        let back = user.mail.looks();
        user.clicks("More");
        (looks, back)
    });
    assert_eq!(guide.run().await, finished());
    // Once they are back, one look shows that the step is still the right one.
    assert_eq!(later.await.unwrap(), ((1, true), 2));
    assert_eq!(guide.requests(), 2);
    assert!(!guide.planner.news(1).0.contains("Bank"));

    // A pause that is over before anyone has looked at it.
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    guide.user.does_in_turn(vec![|user| {
        user.session.pause();
        user.session.resume();
    }]);
    guide.user.does_later(|user| user.clicks("More"));
    assert_eq!(guide.run().await, finished());
    assert_eq!(guide.shown().len(), 2);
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
        // They have to find the password first: five minutes.
        user.mail.is_hidden_for(1000);
    }]);
    assert_eq!(guide.run().await, finished());

    // Not for ever.
    let guide = Guide::new(Answers::Never, [click("More"), done()]);
    guide.user.does_in_turn(vec![|user| {
        user.clicks("More");
        user.mail.is_hidden_for(10_000);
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
