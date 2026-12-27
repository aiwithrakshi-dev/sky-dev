//! What the agent and its card show of a task. Rust keeps it, and the pages only
//! draw it.

use std::{iter, sync::PoisonError, time::Instant};

use serde::Serialize;
use sky_core::{Deed, Language, Risk, StepReport, answered, is_a_bare_secret};
use sky_providers::{Price, Usage};
use sky_store::Totals;
use tauri::{AppHandle, Emitter, Manager};

use super::{Current, drawing};
use crate::{
    history::Spent,
    orb, panel,
    preferences::ModeName,
    voice::{self, allow::is_refused},
};

const EVENT: &str = "task";
/// Why words are not passed on, and what to do instead.
const NOT_HERE: &str = "Sky-Dev does not take passwords or codes. Enter it in the app itself, then say “done” or press “I have done it”.";
const NOT_AT_THIS_STEP: &str = "Sky-Dev does not take passwords or codes. Enter it in the app itself. If you are stuck, say “help” or press “I need help”.";
const NOT_ALONE: &str = "That looks like a password or a code, so Sky-Dev does not take it. Enter it in the app itself. If it is something else, say what to do with it.";
const NOT_IN_WORDS: &str = "That is not enough to allow it. Press one of the two buttons.";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    phase: Phase,
    /// A pause that ends when the user stops using the computer.
    continues_alone: bool,
    /// The user is in another app. A guide waits until they are back, or until
    /// they say that it goes on there.
    away: bool,
    /// They have talked about something else since it ended.
    is_past: bool,
    mode: ModeName,
    /// What the user asked for.
    request: String,
    /// The same, with everything that they have said about it since.
    wish: String,
    /// What is happening right now.
    activity: String,
    warning: Option<String>,
    steps: Vec<StepView>,
    question: Option<Question>,
    /// It is about a single step that was said, and its time stands still. A task is
    /// paused then.
    question_waits: bool,
    result: Option<TaskResult>,
    /// What it has used until now.
    used: Totals,
    #[serde(skip)]
    began: Option<Instant>,
    /// There is something on the screen that the user can clear.
    marks: bool,
    /// What Sky-Dev says about it by itself is in this language.
    #[serde(skip)]
    language: Language,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Working,
    /// In a guide: Sky-Dev waits for the user to do the step.
    YourTurn,
    Paused,
    Ended,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StepView {
    number: u32,
    /// Exactly what to do, in Sky-Dev's own words.
    description: String,
    /// What the model says about it.
    purpose: String,
    /// Why this step would not simply happen, or what to be careful about.
    caution: Option<String>,
    /// What there is to do. `None` for something that is only explained.
    deed: Option<Deed>,
    /// It is about a password or a code, which goes into the app and never in
    /// here.
    theirs: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: u64,
    pub text: String,
    /// Set if it is a request for permission.
    pub permission: Option<Permission>,
    /// It is about a password or a code. The user enters it in the app that
    /// wants it, and only says that they have.
    pub theirs: Option<Theirs>,
    /// The money for today is used up. The task waits for a yes.
    pub budget: Option<Spent>,
}

impl Question {
    /// Whether words answer it.
    pub const fn is_for_words(&self) -> bool {
        self.permission.is_none() && self.theirs.is_none() && self.budget.is_none()
    }
}

/// What a click on the agent does while there is a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Pauses,
    GoesOn,
    /// The user has done the step of a guide, or goes on where they are.
    IsDone,
}

/// How sure Sky-Dev is that something is the user's alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Theirs {
    Surely,
    /// "Shall Chrome save the password?" only mentions one, so a yes or a no is
    /// an answer as well.
    Perhaps,
}

/// What becomes of something that the user says while a task runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    /// They change the task.
    Change,
    /// They answer the question with this number.
    Answer(u64),
    /// They say no to it.
    No(u64),
    /// Nobody gets them, for this reason: they may be a password or a code, or
    /// Sky-Dev waits for a yes, which nobody can say or type.
    Refused(&'static str),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Permission {
    /// Where it would happen, as the user knows it. Both may be empty.
    pub app: String,
    pub window: String,
    /// What kind of risk it is, if it is one.
    pub risk: Option<Risk>,
    pub reason: String,
    /// Silence for this long means no.
    pub seconds: u64,
    /// Nothing happens after a yes. The user is only shown how to do it.
    pub only_shows: bool,
    /// Whoever says yes and this number has seen the question. `None` if only a
    /// button allows it. It is never read out.
    pub number: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct TaskResult {
    worked: bool,
    text: String,
    /// How long it took.
    seconds: u64,
}

impl View {
    pub fn start(&mut self, request: &str, mode: ModeName, language: Language) {
        *self = Self {
            phase: Phase::Working,
            mode,
            request: request.to_owned(),
            wish: request.to_owned(),
            activity: "Starting…".to_owned(),
            began: Some(Instant::now()),
            language,
            ..Self::default()
        };
    }

    /// What the user wants, with everything that they have said about it.
    pub fn wish(&self) -> &str {
        &self.wish
    }

    pub fn change(&mut self, wish: &str) {
        self.wish.push_str("\nThen: ");
        self.wish.push_str(wish);
    }

    /// An answer says what they want as well.
    pub fn add_answer(&mut self, answer: &str) {
        if let Some(question) = &self.question {
            self.wish.push('\n');
            self.wish.push_str(&answered(&question.text, answer));
        }
    }

    /// The same for a button. "I have done it" says nothing about the wish.
    pub fn add_yes_or_no(&mut self, answer: &str) {
        let question = self.question.as_ref();
        if question.is_some_and(|open| open.theirs == Some(Theirs::Perhaps)) {
            self.add_answer(answer);
        }
    }

    /// What was done, for the history. What was only explained is part of it.
    pub fn told(&self) -> Vec<String> {
        let words = |step: &StepView| {
            if step.deed.is_none() && !step.purpose.trim().is_empty() {
                step.purpose.clone()
            } else {
                step.description.clone()
            }
        };
        self.steps.iter().map(words).collect()
    }

    /// What words are for right now.
    pub fn takes_words_as(&self, words: &str) -> Words {
        match &self.question {
            Some(question) if question.theirs.is_some() => Words::Refused(NOT_HERE),
            Some(question) if question.is_for_words() => Words::Answer(question.id),
            Some(question) if is_refused(words, true) => Words::No(question.id),
            // "No, Bob!" is as short as a yes, but says what they want instead.
            Some(_) if is_a_yes(words) && !is_refused(words, false) => Words::Refused(NOT_IN_WORDS),
            None if self.is_at_a_secret() => Words::Refused(NOT_AT_THIS_STEP),
            _ if is_a_bare_secret(words) => Words::Refused(NOT_ALONE),
            _ => Words::Change,
        }
    }

    /// Whether a guide waits for the user to enter a password or a code.
    fn is_at_a_secret(&self) -> bool {
        self.mode == ModeName::Guide
            && [Phase::YourTurn, Phase::Paused].contains(&self.phase)
            && self.steps.last().is_some_and(|step| step.theirs)
    }

    /// The user has said that a question is about no password and no code. Now
    /// they can answer it.
    pub fn is_no_secret(&mut self, id: u64) {
        if let Some(open) = &mut self.question
            && open.id == id
            && open.theirs == Some(Theirs::Perhaps)
        {
            open.theirs = None;
        }
    }

    /// Whether the user is asked something that they can answer in words.
    pub fn is_asking(&self) -> bool {
        let question = self.question.as_ref();
        question.is_some_and(Question::is_for_words)
    }

    /// What the user is asked right now.
    pub const fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    /// Whether Sky-Dev is at work by itself, or shows the user something, and is not
    /// talking with them.
    pub fn is_at_work(&self) -> bool {
        self.is_running() && self.question.is_none()
    }

    /// Whether it waits until the user has done something in their app that is theirs
    /// alone, such as entering a password.
    pub fn is_up_to_them(&self) -> bool {
        self.question
            .as_ref()
            .is_some_and(|question| question.theirs.is_some())
    }

    const fn is_running(&self) -> bool {
        matches!(self.phase, Phase::Working | Phase::YourTurn | Phase::Paused)
    }

    pub fn is_paused(&self) -> bool {
        self.phase == Phase::Paused
    }

    /// Whether there is something on the screen that can be cleared.
    pub const fn has_marks(&self) -> bool {
        self.marks
    }

    /// What a click on the agent does to a task, or to the question of a single step.
    /// `None` if there is neither.
    pub fn after_a_click(&self) -> Option<Click> {
        let asks = self.question.is_some();
        match self.phase {
            // It would go on by itself in a moment, so that is not what they want.
            Phase::Paused if self.continues_alone => Some(Click::Pauses),
            Phase::Paused => Some(Click::GoesOn),
            // A single step has no phase of its own.
            _ if asks && self.question_waits => Some(Click::GoesOn),
            _ if asks => Some(Click::Pauses),
            Phase::Idle | Phase::Ended => None,
            Phase::YourTurn => Some(Click::IsDone),
            Phase::Working if self.away => Some(Click::IsDone),
            Phase::Working => Some(Click::Pauses),
        }
    }

    pub fn end(&mut self, worked: bool, text: String) {
        self.phase = Phase::Ended;
        self.away = false;
        self.activity.clear();
        self.question = None;
        let seconds = self.began.map_or(0, |began| began.elapsed().as_secs());
        self.result = Some(TaskResult {
            worked,
            text,
            seconds,
        });
    }

    /// Something else is done now, and what came of the last task would look like the answer
    /// to that. "Do it for me" still means the last guide.
    pub fn makes_room(&mut self) {
        self.result = None;
    }

    /// A model has answered.
    pub fn used(&mut self, usage: &Usage, price: Option<Price>) {
        self.used.requests += 1;
        self.used.input_tokens += usage.total_input();
        self.used.output_tokens += usage.output;
        match usage.nanodollars(price) {
            Some(cost) => self.used.nanodollars += cost,
            None => self.used.unpriced_requests += 1,
        }
    }

    /// How Sky-Dev works right now, and whether that is paused. `None` if there is no task,
    /// or one that tells it in another way.
    pub fn status(&self) -> Option<(ModeName, bool)> {
        let is_shown = self.is_running() && self.mode != ModeName::Guide;
        is_shown.then_some((self.mode, self.phase == Phase::Paused))
    }

    pub fn warn(&mut self, warning: &str) {
        self.warning = Some(warning.to_owned());
    }

    pub fn set_activity(&mut self, activity: &str) {
        activity.clone_into(&mut self.activity);
        self.away = false;
        if self.phase == Phase::YourTurn {
            self.phase = Phase::Working;
        }
    }

    pub fn set_away(&mut self) {
        // They may be looking for their password. The line stays locked.
        if self.is_at_a_secret() {
            return;
        }
        self.set_activity(
            "You are in another app. Sky-Dev waits until you go back. To go on where you are now, press “Go on here”.",
        );
        self.away = true;
    }

    /// The user can see the step and is to do it. Returns what is read out to
    /// someone who has asked aloud.
    pub fn your_turn(&mut self) -> Option<String> {
        if ![Phase::Working, Phase::YourTurn].contains(&self.phase) {
            return None;
        }
        self.phase = Phase::YourTurn;
        self.away = false;
        self.step_aloud()
    }

    /// They are in the app of the step again, which has been read out before.
    pub fn is_back(&mut self) {
        if self.away && self.phase == Phase::Working {
            self.away = false;
            self.phase = Phase::YourTurn;
        }
    }

    pub fn is_their_turn(&self) -> bool {
        self.phase == Phase::YourTurn
    }

    /// Whether this task is to show something, also if it is over.
    pub fn is_a_guide(&self) -> bool {
        self.mode == ModeName::Guide && self.phase != Phase::Idle && !self.is_past
    }

    /// The user talks about something else now.
    pub const fn is_over_and_done(&mut self) {
        self.is_past = true;
    }

    /// Nobody may guess the number of a permission. From here on, only a button counts.
    pub fn takes_no_voice(&mut self, question: u64) {
        let open = self.question.as_mut().filter(|open| open.id == question);
        if let Some(permission) = open.and_then(|open| open.permission.as_mut()) {
            permission.number = None;
        }
    }

    /// Whether a guide is under way, and nothing else is asked of the user. It
    /// may be planning already when their "done" arrives: a word takes a moment
    /// to be understood.
    pub fn guides(&self) -> bool {
        self.mode == ModeName::Guide
            && [Phase::Working, Phase::YourTurn].contains(&self.phase)
            && self.question.is_none()
    }

    /// The step that the user is to do, after whatever was explained just before
    /// it. Warnings come first, and Sky-Dev's own English words only if the
    /// model has said nothing.
    pub fn step_aloud(&self) -> Option<String> {
        let (step, before) = self.steps.split_last()?;
        let explained = before
            .iter()
            .rev()
            .take_while(|step| step.deed.is_none())
            .count();
        let parts = before
            .iter()
            .skip(before.len() - explained)
            .chain(iter::once(step))
            .flat_map(|step| {
                let says = if step.purpose.trim().is_empty() {
                    &step.description
                } else {
                    &step.purpose
                };
                step.caution.iter().chain(iter::once(says))
            });
        Some(parts.cloned().collect::<Vec<_>>().join(" "))
    }

    pub fn pause(&mut self, continues_alone: bool) {
        if self.is_running() {
            self.phase = Phase::Paused;
            self.continues_alone = continues_alone;
        } else {
            // Without a question, the task has ended in the meantime.
            self.question_waits = self.question.is_some();
        }
    }

    pub fn resume(&mut self) {
        self.question_waits = false;
        if self.phase == Phase::Paused {
            self.phase = Phase::Working;
        }
    }

    pub fn ask(&mut self, question: Question) {
        self.question = Some(question);
        self.question_waits = false;
    }

    /// Takes a question away, unless a newer one has replaced it.
    pub fn answered(&mut self, id: u64) {
        if self.question.as_ref().is_some_and(|open| open.id == id) {
            self.question = None;
            self.question_waits = false;
        }
    }

    /// Adds a step, or shows the last one anew. Returns whether that one has a
    /// warning that it did not have before.
    pub fn add_step(&mut self, report: &StepReport) -> bool {
        let caution = if self.mode == ModeName::Guide {
            drawing::caution(report, self.language)
        } else if report.for_the_user {
            Some("Sky-Dev would leave this to you.".to_owned())
        } else {
            report
                .would_ask
                .map(|reason| format!("Sky-Dev would ask you first, because {reason}."))
        };
        // An explanation has words of its own.
        let explained = report
            .annotation
            .as_ref()
            .and_then(|annotation| annotation.text.clone());
        let step = StepView {
            number: report.number,
            description: report.description.clone(),
            purpose: explained.unwrap_or_else(|| report.purpose.clone()),
            caution: caution.clone(),
            deed: report.deed,
            theirs: report.for_the_user,
        };
        match self.steps.last_mut() {
            Some(last)
                if last.number == report.number && last.deed.is_some() && step.deed.is_some() =>
            {
                let is_new = last.caution != caution;
                *last = step;
                caution.is_some() && is_new
            }
            _ => {
                self.steps.push(step);
                false
            }
        }
    }
}

/// Whether words are a yes, also with something behind it. "Yes, but send it to
/// Bob" is something new.
fn is_a_yes(words: &str) -> bool {
    /// It is no longer than this in any language that is not listed here.
    const LONGEST: (usize, usize) = (2, 16);
    const YES: &[&str] = &[
        "allow",
        "evet",
        "haan",
        "ja",
        "ok",
        "okay",
        "oui",
        "sim",
        "sure",
        "sì",
        "sí",
        "tak",
        "yeah",
        "yep",
        "yes",
        "да",
        "так",
        "हां",
        "हाँ",
        "ಹೌದು",
        "はい",
        "好的",
        "是的",
        "네",
        "نعم",
    ];
    const BUT: &[&str] = &[
        "aber",
        "ale",
        "ama",
        "but",
        "ma",
        "maar",
        "mais",
        "mas",
        "pero",
        "но",
        "але",
        "लेकिन",
        "ಆದರೆ",
    ];
    let lower = words.to_lowercase();
    let mut each = lower
        .split(|letter: char| !letter.is_alphabetic())
        .filter(|word| !word.is_empty() && *word != "please");
    let first = each.next().unwrap_or_default();
    let rest: Vec<&str> = each.collect();
    let says_yes = YES.contains(&first) || first == "go" && rest.first() == Some(&"ahead");
    let is_short =
        words.split_whitespace().count() <= LONGEST.0 && words.chars().count() <= LONGEST.1;
    is_short || says_yes && !rest.iter().any(|word| BUT.contains(word))
}

/// Whether there is something on the screen that the user can clear.
pub fn set_marks(app: &AppHandle, marks: bool) {
    if read(app, |view| view.marks) != marks {
        update(app, |view| view.marks = marks);
        // The agent may have made way for them.
        if !marks {
            orb::settle(app);
        }
    }
}

/// Changes what the agent and its card show.
pub fn update(app: &AppHandle, change: impl FnOnce(&mut View)) {
    let current = app.state::<Current>();
    let asked = |view: &View| view.question.as_ref().map(|question| question.id);
    let place = |view: &View| (view.is_at_work(), view.is_up_to_them());
    let (view, moves, asks) = {
        let mut view = current.view.lock().unwrap_or_else(PoisonError::into_inner);
        let (was, before) = (place(&view), asked(&view));
        change(&mut view);
        let moves = was != place(&view);
        (view.clone(), moves, before != asked(&view))
    };
    for label in [orb::LABEL, panel::LABEL] {
        if let Err(error) = app.emit_to(label, EVENT, &view) {
            tracing::error!(%error, label, "could not show how the task goes");
        }
    }
    if asks {
        voice::asks(app, asked(&view));
    }
    // It works from the corner, and talks in the middle.
    if moves {
        orb::settle(app);
    }
}

pub fn read<T>(app: &AppHandle, read: impl FnOnce(&View) -> T) -> T {
    let current = app.state::<Current>();
    let view = current.view.lock().unwrap_or_else(PoisonError::into_inner);
    read(&view)
}

#[cfg(test)]
mod tests {
    use sky_core::{Annotation, Shape};

    use super::*;

    fn start(view: &mut View, request: &str, mode: ModeName) {
        view.start(request, mode, Language::English);
    }

    fn report(number: u32, would_ask: Option<&'static str>) -> StepReport {
        StepReport {
            number,
            description: "Click the button “Send”".to_owned(),
            purpose: "Schicke sie ab.".to_owned(),
            at: None,
            element: None,
            from: None,
            deed: Some(Deed::Click),
            annotation: None,
            would_ask,
            for_the_user: false,
        }
    }

    #[test]
    fn a_task_tells_what_it_has_used_and_how_it_works() {
        let mut view = View::default();
        assert_eq!(view.status(), None);
        start(&mut view, "Send it", ModeName::Control);
        assert_eq!(view.status(), Some((ModeName::Control, false)));
        view.pause(false);
        assert_eq!(view.status(), Some((ModeName::Control, true)));
        view.resume();

        let usage = Usage {
            input: 1000,
            output: 50,
            ..Usage::default()
        };
        view.used(&usage, None);
        let used = (view.used.requests, view.used.unpriced_requests);
        assert_eq!(used, (1, 1));
        let tokens = (view.used.input_tokens, view.used.output_tokens);
        assert_eq!(tokens, (1000, 50));

        view.end(true, "Sent.".to_owned());
        assert_eq!(view.status(), None);
        assert!(view.result.as_ref().is_some_and(|result| result.worked));
        // The next one begins with nothing.
        start(&mut view, "How do I send it?", ModeName::Guide);
        assert_eq!(view.used, Totals::default());
        // A guide has a button of its own on the screen.
        assert_eq!(view.status(), None);
    }

    #[test]
    fn a_guide_waits_for_the_user_and_says_what_to_do() {
        let mut view = View::default();
        start(&mut view, "How do I send it?", ModeName::Guide);
        assert!(!view.add_step(&report(1, None)));
        assert_eq!(view.your_turn().as_deref(), Some("Schicke sie ab."));
        assert!(view.is_their_turn() && view.guides());

        // The Decider had doubts: the same step, now with a warning.
        let warning = "Careful: this may send or publish something.";
        let doubted = report(1, Some("this may send or publish something"));
        assert!(view.add_step(&doubted));
        assert!(!view.add_step(&doubted));
        assert_eq!(view.steps.len(), 1);
        assert_eq!(
            view.step_aloud().unwrap(),
            format!("{warning} Schicke sie ab.")
        );

        // A pause ends the waiting, and going on does not begin it by itself.
        view.pause(false);
        assert!(!view.is_their_turn() && !view.guides());
        assert_eq!(view.your_turn(), None);
        view.resume();
        assert_eq!(view.phase, Phase::Working);
        view.your_turn();
        view.set_activity("Looking at the screen…");
        assert!(!view.is_their_turn() && view.guides());
        view.ask(Question {
            id: 3,
            text: "Which Ana?".to_owned(),
            permission: None,
            theirs: None,
            budget: None,
        });
        assert!(!view.guides());
        view.answered(3);

        // Without words of the model, Sky-Dev's own are said.
        let silent = StepReport {
            purpose: " ".to_owned(),
            ..report(2, None)
        };
        view.add_step(&silent);
        assert_eq!(
            view.step_aloud().as_deref(),
            Some("Click the button “Send”")
        );
        view.end(true, "Done".to_owned());
        assert_eq!(view.your_turn(), None);
        assert!(!view.guides());
    }

    #[test]
    fn an_explanation_is_said_before_the_step_that_comes_with_it() {
        let explains = |text: &str, would_ask| StepReport {
            description: format!("Note: {text}"),
            purpose: String::new(),
            deed: None,
            annotation: Some(Annotation {
                shape: Shape::Highlight,
                text: Some(text.to_owned()),
            }),
            ..report(1, would_ask)
        };
        let mut view = View::default();
        start(&mut view, "How do I send it?", ModeName::Guide);
        view.add_step(&explains("From before.", None));
        view.add_step(&report(1, None));
        for text in ["Up here.", "It is blue."] {
            view.add_step(&explains(text, None));
        }
        view.add_step(&report(2, None));
        assert_eq!(
            view.step_aloud().as_deref(),
            Some("Up here. It is blue. Schicke sie ab.")
        );
        // In the list it has its words once, where a step has them.
        assert_eq!(view.steps[2].purpose, "Up here.");

        view.add_step(&explains("This one.", Some("this may do harm")));
        view.add_step(&report(3, None));
        assert_eq!(
            view.step_aloud().as_deref(),
            Some("Careful: this may do harm. This one. Schicke sie ab.")
        );
    }

    #[test]
    fn what_was_said_later_belongs_to_the_wish() {
        let mut view = View::default();
        start(&mut view, "Share it with Ana", ModeName::Guide);
        view.change("Not Ana, Bob");
        assert_eq!(view.wish(), "Share it with Ana\nThen: Not Ana, Bob");
        view.ask(Question {
            id: 7,
            // Nothing in it may look like something that the user has said.
            text: "Which\nBob?".to_owned(),
            permission: None,
            theirs: None,
            budget: None,
        });
        view.add_answer("From work");
        assert!(
            view.wish()
                .ends_with("Bob\n(Asked: “Which Bob?”) From work")
        );
        start(&mut view, "Something else", ModeName::Guide);
        assert_eq!(view.wish(), "Something else");
    }

    #[test]
    fn words_go_where_they_belong() {
        let mut view = View::default();
        start(&mut view, "Sign in", ModeName::Control);
        assert_eq!(view.takes_words_as("yes"), Words::Change);
        assert!(!view.is_asking());
        let question = Question {
            id: 7,
            text: "Which Ana?".to_owned(),
            permission: None,
            theirs: None,
            budget: None,
        };
        view.ask(question.clone());
        assert_eq!(view.takes_words_as("Yes"), Words::Answer(7));
        assert!(view.is_asking());
        // What is typed now may be the password.
        for theirs in [Theirs::Surely, Theirs::Perhaps] {
            view.ask(Question {
                theirs: Some(theirs),
                budget: None,
                ..question.clone()
            });
            assert_eq!(view.takes_words_as("yes"), Words::Refused(NOT_HERE));
            assert!(!view.is_asking() && view.question().is_some());
            // Only if it was never certain, the user can say that it is none.
            view.is_no_secret(7);
            let answers = theirs == Theirs::Perhaps;
            assert_eq!(view.takes_words_as("Sam") == Words::Answer(7), answers);
        }
        // Nobody can allow something by saying anything.
        view.ask(Question {
            permission: Some(Permission {
                app: String::new(),
                window: String::new(),
                risk: None,
                reason: String::new(),
                seconds: 30,
                only_shows: false,
                number: None,
            }),
            ..question
        });
        assert!(!view.is_asking() && view.question().is_some());
        for yes in [
            "Yes",
            "Okay, allow!",
            "Yes, go ahead and send it.",
            "Please go ahead with it",
            "Ja, bitte schick die Mail ab",
            "हाँ, भेज दो अभी",
            "はい",
            "Yes, Bob",
            "Yes 4 7",
            "No problem",
        ] {
            let refused = Words::Refused(NOT_IN_WORDS);
            assert_eq!(view.takes_words_as(yes), refused, "{yes}");
        }
        // But a no needs no button.
        for no in ["No.", "Don't send it", "नहीं", "ಬೇಡ"] {
            assert_eq!(view.takes_words_as(no), Words::No(7), "{no}");
        }
        // They want something else now, and the question goes away.
        for wish in [
            "No, Bob!",
            "No, seven.",
            "Not yet.",
            "Never mind.",
            "नहीं, बॉब।",
            "ಅನಾ ಬೇಡ.",
            "No, send it to Bob",
            "Yes, but send it to Bob instead",
            "Da fehlt noch der Anhang",
            "先不要发送，改成给鲍勃发送那封邮件吧，谢谢",
        ] {
            assert_eq!(view.takes_words_as(wish), Words::Change, "{wish}");
        }
        view.answered(7);
        assert_eq!(view.takes_words_as("yes"), Words::Change);
        // Somebody has typed the code into the wrong window.
        assert_eq!(view.takes_words_as("482913"), Words::Refused(NOT_ALONE));
    }

    #[test]
    fn a_password_is_not_taken_at_its_own_step() {
        let mut view = View::default();
        start(&mut view, "How do I sign in?", ModeName::Guide);
        let password = StepReport {
            for_the_user: true,
            ..report(1, None)
        };
        view.add_step(&password);
        view.your_turn();
        let refused = Words::Refused(NOT_AT_THIS_STEP);
        assert_eq!(view.takes_words_as("correct horse battery"), refused);
        // They look for it in another app.
        view.set_away();
        assert_eq!(view.takes_words_as("correct horse battery"), refused);
        view.pause(false);
        assert_eq!(view.takes_words_as("correct horse battery"), refused);
        // The next one is planned already.
        view.resume();
        assert_eq!(view.takes_words_as("Where is it?"), Words::Change);
        view.add_step(&report(2, None));
        view.your_turn();
        assert_eq!(view.takes_words_as("Where is it?"), Words::Change);
    }

    #[test]
    fn a_yes_with_a_button_belongs_to_the_wish() {
        let mut view = View::default();
        start(&mut view, "Sign up for it", ModeName::Guide);
        let question = Question {
            id: 7,
            text: "Should Chrome save the password?".to_owned(),
            permission: None,
            theirs: Some(Theirs::Perhaps),
            budget: None,
        };
        view.ask(question.clone());
        view.add_yes_or_no("No.");
        let asked = "Sign up for it\n(Asked: “Should Chrome save the password?”) No.";
        assert_eq!(view.wish(), asked);
        view.ask(Question {
            theirs: Some(Theirs::Surely),
            budget: None,
            ..question
        });
        view.add_yes_or_no("No.");
        assert_eq!(view.wish(), asked);
    }

    #[test]
    fn a_guide_that_waits_elsewhere_can_go_on_there() {
        let mut view = View::default();
        start(&mut view, "How do I send it?", ModeName::Guide);
        view.set_away();
        assert!(view.away && view.activity.contains("Go on here"));
        view.set_activity("Looking at the screen…");
        assert!(!view.away);
        // They leave while a step waits for them.
        view.add_step(&report(1, None));
        view.your_turn();
        view.set_away();
        assert!(view.away && !view.is_their_turn());
        view.is_back();
        assert!(!view.away && view.is_their_turn());
        view.set_away();
        view.end(false, "Stopped.".to_owned());
        assert!(!view.away);
    }

    #[test]
    fn a_preview_says_what_sky_dev_would_do() {
        let mut view = View::default();
        start(&mut view, "Send it", ModeName::Preview);
        assert!(!view.guides());
        view.add_step(&report(1, Some("this may send or publish something")));
        let caution = view.steps[0].caution.as_deref().unwrap();
        assert!(caution.contains("would ask you first"), "{caution}");
    }

    #[test]
    fn what_sky_dev_says_by_itself_is_in_the_chosen_language() {
        for (language, begins) in [
            (Language::Hindi, "ध्यान दीजिए"),
            (Language::Kannada, "ಎಚ್ಚರಿಕೆ"),
        ] {
            let mut view = View::default();
            view.start("…", ModeName::Guide, language);
            view.add_step(&report(1, Some("this may send or publish something")));
            let said = view.step_aloud().unwrap();
            assert!(said.starts_with(begins), "{said}");
        }
    }

    #[test]
    fn a_click_does_what_makes_sense_right_now() {
        let mut view = View::default();
        assert_eq!(view.after_a_click(), None);
        start(&mut view, "How do I send it?", ModeName::Guide);
        assert!(view.is_at_work());
        assert_eq!(view.after_a_click(), Some(Click::Pauses));
        view.pause(false);
        assert_eq!(view.after_a_click(), Some(Click::GoesOn));
        view.resume();
        view.add_step(&report(1, None));
        view.your_turn();
        assert_eq!(view.after_a_click(), Some(Click::IsDone));
        view.set_away();
        assert_eq!(view.after_a_click(), Some(Click::IsDone));
        view.ask(Question {
            id: 1,
            text: "Which Ana?".to_owned(),
            permission: None,
            theirs: None,
            budget: None,
        });
        // It talks with them now.
        assert!(!view.is_at_work());
        assert_eq!(view.after_a_click(), Some(Click::Pauses));
        assert!(view.is_a_guide());
        view.end(true, "Done".to_owned());
        assert_eq!(view.after_a_click(), None);
        // "Do it for me" is about this one.
        assert!(view.is_a_guide() && !view.is_at_work());
    }

    #[test]
    fn a_click_keeps_a_pause_that_would_end_by_itself() {
        let mut view = View::default();
        start(&mut view, "Send it", ModeName::Preview);
        // They have moved the mouse on their way to the agent.
        view.pause(true);
        assert_eq!(view.after_a_click(), Some(Click::Pauses));
        view.pause(false);
        assert_eq!(view.after_a_click(), Some(Click::GoesOn));
    }

    #[test]
    fn the_question_of_a_single_step_can_wait_as_well() {
        let question = |id| Question {
            id,
            text: "Press alt+f4 in Notepad".to_owned(),
            permission: None,
            theirs: None,
            budget: None,
        };
        // The card may still show the task before it.
        let mut over = View::default();
        start(&mut over, "Send it", ModeName::Control);
        over.end(true, "Done".to_owned());
        for mut view in [View::default(), over] {
            let phase = view.phase;
            view.ask(question(1));
            assert_eq!(view.after_a_click(), Some(Click::Pauses));
            view.pause(false);
            assert!(view.question_waits && view.phase == phase);
            assert_eq!(view.after_a_click(), Some(Click::GoesOn));
            view.resume();
            assert_eq!(view.after_a_click(), Some(Click::Pauses));

            // The next one has a time of its own.
            view.pause(false);
            view.ask(question(2));
            assert!(!view.question_waits);
            view.pause(false);
            view.answered(2);
            assert!(!view.question_waits);
            assert_eq!(view.after_a_click(), None);
            // The mouse was moved once more, and there is nothing left that could wait.
            view.pause(false);
            assert!(!view.question_waits);
        }
    }
}
