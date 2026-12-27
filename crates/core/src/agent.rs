//! The loop: look, plan, check, act, and look again.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use sky_platform::{Element, Key, MouseButton, PlatformError, Point};
use sky_providers::{
    Decider, Input, Planner, ProviderError, Reply, Request, Stop, Timing, ToolCall, ToolResult,
    Turn, Usage,
};
use tokio::time::{sleep, timeout};

use crate::{
    Caution, Observation, Risk, Session, Verdict,
    action::{Action, ClickKind, Direction, Place, Step, parse, tools},
    gate::judge,
    prompt,
};

/// Room for the model to think as well as answer.
const REPLY_TOKENS: u32 = 16_000;
/// A model that keeps making invalid calls will not get better.
const MOST_MISTAKES: u32 = 5;
/// The same step again and again gets nowhere.
const MOST_REPEATS: u32 = 3;
/// Steps from one reply. More would be a model that does not look where it
/// is going.
const MOST_AT_ONCE: usize = 5;
const SKIPPED: &str = "Not done: a step before it in the same reply was not done.";

/// Looks at the computer, and draws on it.
#[async_trait::async_trait]
pub trait Desktop: Send + Sync {
    async fn observe(&self) -> Result<Observation, PlatformError>;

    /// Shows the user where a step happens, or would happen.
    async fn point_out(&self, report: &StepReport);
}

/// Uses the computer.
#[async_trait::async_trait]
pub trait Hands: Send + Sync {
    async fn act(&self, step: &Move) -> Result<(), PlatformError>;
}

/// The user, as far as the agent can reach them.
#[async_trait::async_trait]
pub trait Person: Send + Sync {
    /// Asks for permission. Dropped when the time is up.
    async fn confirm(&self, confirmation: &Confirmation) -> bool;

    /// `None` if the user does not want to answer.
    async fn answer(&self, question: &str) -> Option<String>;

    fn tell(&self, event: Event);
}

/// A step with its places worked out, in screen units.
#[derive(Debug, Clone, PartialEq)]
pub enum Move {
    Click {
        at: Point,
        /// The control there, as it was when the step was checked.
        element: Option<Element>,
        button: MouseButton,
        count: u8,
    },
    Drag {
        from: Point,
        to: Point,
    },
    Scroll {
        at: Option<Point>,
        element: Option<Element>,
        right: i32,
        down: i32,
    },
    TypeText(String),
    PressKeys(Vec<Key>),
    OpenApp(String),
    FocusWindow(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Confirmation {
    /// Exactly what would happen, and to what.
    pub step: String,
    pub reason: &'static str,
    pub time: Duration,
}

/// What the user gets to see of a step.
#[derive(Debug, Clone, PartialEq)]
pub struct StepReport {
    pub number: u32,
    pub description: String,
    pub purpose: String,
    /// Where on the screen, if it is one place.
    pub at: Option<Point>,
    /// The control at that place.
    pub element: Option<Element>,
    /// In a preview: why Sky-Dev would ask first.
    pub would_ask: Option<&'static str>,
    /// In a preview: only the user may do this.
    pub for_the_user: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Looking,
    Planning,
    /// A piece of what the model says while it plans.
    Says(String),
    Step(StepReport),
    /// The model named in the settings used this much.
    PlannerUsed(Usage, Timing),
    DeciderUsed(Usage, Timing),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The model's summary.
    Finished(String),
    Stopped,
    TooManySteps(u32),
    TooMuchTime(Duration),
    /// The model repeats itself or keeps making mistakes.
    Stuck,
    PlannerFailed(ProviderError),
    ScreenFailed(PlatformError),
}

/// Why a step was not carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The place it names is not there. In words for the model.
    NoPlace(String),
    /// Only the user may enter passwords and codes.
    HandOver,
    /// The user did not allow it, or did not answer in time.
    NotAllowed,
    /// Nobody could say whether it is harmless.
    Unclear,
    /// The user has used the computer since it was looked at.
    TakenOver,
    /// It needs the mouse or keyboard, which this task may not use.
    NoControl,
    /// The user wants to keep the mouse and keyboard.
    KeepsControl,
    Failed(PlatformError),
}

impl Refusal {
    fn for_model(&self) -> String {
        let text = match self {
            Self::NoPlace(problem) => return format!("Not done: {problem}."),
            Self::Failed(error) => return format!("Not done: {error}"),
            Self::HandOver => {
                "Not done: only the person may enter passwords and codes. Use ask_user to ask them to do it."
            }
            Self::NotAllowed => {
                "Not done: the person did not allow this. Do not try to reach the same result another way."
            }
            Self::Unclear => "Not done.",
            Self::TakenOver => {
                "Not done: the person used the computer in the meantime. Look at the screen again."
            }
            Self::NoControl => {
                "Not done: this needs the mouse or keyboard, which Sky-Dev may not use for this task. Find another way, or end the task and say what is missing."
            }
            Self::KeepsControl => {
                "Not done: the person wants to keep the mouse and keyboard. Find another way, or end the task and say what is missing."
            }
        };
        text.to_owned()
    }
}

/// How one step ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Taken {
    /// Carried out. Says exactly what was done.
    Done(String),
    /// Shown to the user and not carried out: a preview, or a step that only
    /// points something out.
    Shown(StepReport),
    NotDone(Refusal),
    Stopped,
}

#[derive(Clone)]
pub enum Mode {
    /// Plans and shows. There is nothing here that could act.
    Preview,
    /// Uses the mouse and keyboard.
    Control(Arc<dyn Hands>),
    /// Leaves them to the user.
    Background {
        hands: Arc<dyn Hands>,
        /// To continue with if a step needs the mouse or keyboard and the user
        /// allows it.
        control: Option<Arc<dyn Hands>>,
    },
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub planner_model: String,
    pub decider_model: String,
    pub most_steps: u32,
    pub most_time: Duration,
    /// No answer within this time means no.
    pub time_to_confirm: Duration,
    /// When to ask the user first.
    pub caution: Caution,
}

pub struct Agent {
    pub planner: Arc<dyn Planner>,
    pub decider: Arc<dyn Decider>,
    pub desktop: Arc<dyn Desktop>,
    pub person: Arc<dyn Person>,
    pub mode: Mode,
    pub settings: Settings,
}

/// What the agent works with right now.
struct Reach<'a> {
    /// `None` in a preview.
    hands: Option<&'a Arc<dyn Hands>>,
    /// What the user can still allow.
    control: Option<&'a Arc<dyn Hands>>,
}

/// What a step is checked against.
struct Check<'a> {
    number: u32,
    screen: &'a Observation,
    /// What the user wants, including later changes.
    wishes: &'a [String],
    session: &'a Session,
    /// How often the task had been paused when the screen was looked at.
    pauses: u64,
    /// When the user asked for exactly this step, if they did.
    asked: Option<Instant>,
}

/// How a step ended, in words for the model.
enum After {
    /// Continue with this result.
    Result {
        text: String,
        failed: bool,
    },
    End(Outcome),
}

impl After {
    fn worked(text: impl Into<String>) -> Self {
        Self::Result {
            text: text.into(),
            failed: false,
        }
    }

    fn failed(text: impl Into<String>) -> Self {
        Self::Result {
            text: text.into(),
            failed: true,
        }
    }
}

impl Agent {
    /// Runs one task to its end. Stopping the session ends it at once: the
    /// work is dropped wherever it is, which also closes connections.
    pub async fn run(&self, task: &str, session: &Session) -> Outcome {
        let limit = self.settings.most_time;
        tokio::select! {
            biased;
            () = session.cancel().cancelled() => Outcome::Stopped,
            () = sleep(limit) => Outcome::TooMuchTime(limit),
            outcome = self.work(task, session) => outcome,
        }
    }

    /// Takes one step that the user asked for in so many words. There is no
    /// plan and no model that looks at the screen, but the step passes the
    /// same safety gate as a planned one, and stopping ends it at once.
    /// `asked` is when the words were understood.
    pub async fn take(&self, step: Step, said: &str, asked: Instant, session: &Session) -> Taken {
        tokio::select! {
            biased;
            () = session.cancel().cancelled() => Taken::Stopped,
            () = sleep(self.settings.most_time) => {
                Taken::NotDone(Refusal::Failed(PlatformError::TimedOut("That step")))
            }
            taken = self.take_one(step, said, asked, session) => taken,
        }
    }

    async fn take_one(&self, step: Step, said: &str, asked: Instant, session: &Session) -> Taken {
        // A task waits here until the user lets it go on. A single step that
        // waited would happen long after it was said.
        if session.is_paused() {
            return Taken::NotDone(Refusal::TakenOver);
        }
        let pauses = session.pauses();
        let screen = if step.action.is_judged_by_the_screen() {
            match self.desktop.observe().await {
                Ok(screen) => screen,
                Err(error) => return Taken::NotDone(Refusal::Failed(error)),
            }
        } else {
            Observation::default()
        };
        let check = Check {
            number: 1,
            screen: &screen,
            wishes: &[said.to_owned()],
            session,
            pauses,
            asked: Some(asked),
        };
        self.attempt(&step, check, &mut self.reach()).await
    }

    fn reach(&self) -> Reach<'_> {
        match &self.mode {
            Mode::Preview => Reach {
                hands: None,
                control: None,
            },
            Mode::Control(hands) => Reach {
                hands: Some(hands),
                control: None,
            },
            Mode::Background { hands, control } => Reach {
                hands: Some(hands),
                control: control.as_ref(),
            },
        }
    }

    async fn work(&self, task: &str, session: &Session) -> Outcome {
        let mut request = Request {
            model: self.settings.planner_model.clone(),
            system: prompt::system(&self.mode),
            turns: Vec::new(),
            tools: tools(),
            answer_schema: None,
            max_tokens: REPLY_TOKENS,
        };
        let mut reach = self.reach();
        // What the user wants, including later changes.
        let mut wishes = vec![task.to_owned()];
        let mut news = vec![Input::Text(prompt::said(task))];
        let mut results: Vec<ToolResult> = Vec::new();
        let mut seen: Option<Observation> = None;
        let mut steps = 0;
        let mut mistakes = 0;
        let mut last_step: Option<(Action, u32)> = None;

        loop {
            session.until_running().await;
            for wish in session.take_instructions() {
                news.push(Input::Text(format!(
                    "{} (This replaces your plan where they differ.)",
                    prompt::said(&wish)
                )));
                wishes.push(wish);
            }

            let pauses = session.pauses();
            self.person.tell(Event::Looking);
            let now = match self.desktop.observe().await {
                Ok(now) => now,
                Err(error) => return Outcome::ScreenFailed(error),
            };
            news.extend(describe_changes(&now, seen.as_ref()));
            add_turn(&mut request.turns, &mut results, &mut news);
            let current = seen.insert(now);

            self.person.tell(Event::Planning);
            let reply = tokio::select! {
                biased;
                // The new wish makes this plan pointless.
                () = session.until_instructed() => continue,
                reply = self.plan(&request, session) => reply,
            };
            let reply = match reply {
                Ok(reply) => reply,
                Err(error) => return Outcome::PlannerFailed(error),
            };
            self.person
                .tell(Event::PlannerUsed(reply.usage, reply.timing));

            let calls = reply.calls.clone();
            let (stop, text) = (reply.stop, reply.text.clone());
            request.turns.push(Turn::Model(reply));
            if calls.is_empty() {
                if stop == Stop::Finished && !text.trim().is_empty() {
                    return Outcome::Finished(text);
                }
                mistakes += 1;
                if mistakes >= MOST_MISTAKES {
                    return Outcome::Stuck;
                }
                news.push(Input::Text(
                    "That reply was cut off or empty. Call a tool.".to_owned(),
                ));
                continue;
            }

            // Steps from one reply are carried out in order, until one of
            // them cannot be. Every call gets a result, or the provider
            // refuses the conversation.
            let model_saw: &Observation = current;
            let mut now: Option<Observation> = None;
            let mut skip: Option<&'static str> = None;
            for (index, call) in calls.iter().enumerate() {
                if index == MOST_AT_ONCE {
                    skip = Some("Not done: at most five tools in one reply.");
                }
                if let Some(reason) = skip {
                    results.push(result(call, reason.to_owned(), true));
                    continue;
                }
                let step = match parse(call) {
                    Ok(step) => step,
                    Err(problem) => {
                        mistakes += 1;
                        if mistakes >= MOST_MISTAKES {
                            return Outcome::Stuck;
                        }
                        results.push(result(call, format!("Invalid call: {problem}."), true));
                        skip = Some(SKIPPED);
                        continue;
                    }
                };
                if repeats(&mut last_step, &step.action) >= MOST_REPEATS {
                    return Outcome::Stuck;
                }
                let alone = matches!(step.action, Action::Done(_) | Action::AskUser(_));
                if index > 0 && alone {
                    let reason =
                        "Not done: call this tool alone, once you have seen what your steps did.";
                    results.push(result(call, reason.to_owned(), true));
                    skip = Some(SKIPPED);
                    continue;
                }
                // The steps before may have changed what is there, so this
                // one is judged by a fresh look. A preview changes nothing.
                if index > 0 && reach.hands.is_some() {
                    let fresh = match self.desktop.observe().await {
                        Ok(fresh) => fresh,
                        Err(error) => return Outcome::ScreenFailed(error),
                    };
                    let moved = fresh.changed_since(Some(model_saw)).next().is_some();
                    if moved && step.action.uses_pixels() {
                        let reason = "Not done: the screen has changed since your picture, so the place may be wrong. Look at the new picture.";
                        results.push(result(call, reason.to_owned(), true));
                        skip = Some(SKIPPED);
                        continue;
                    }
                    now = Some(fresh);
                }
                // Finishing is always possible.
                if !matches!(step.action, Action::Done(_)) {
                    if steps == self.settings.most_steps {
                        return Outcome::TooManySteps(steps);
                    }
                    steps += 1;
                }
                mistakes = 0;
                session.until_running().await;
                let after = if session.has_instructions() {
                    After::failed("Not done: the person has just said something new.")
                } else {
                    let check = Check {
                        number: steps,
                        screen: now.as_ref().unwrap_or(model_saw),
                        wishes: &wishes,
                        session,
                        pauses,
                        asked: None,
                    };
                    self.take_step(step, check, &mut reach).await
                };
                match after {
                    After::End(outcome) => return outcome,
                    After::Result { text, failed } => {
                        results.push(result(call, text, failed));
                        if failed {
                            skip = Some(SKIPPED);
                        } else if alone {
                            skip = Some("Not done: plan again, now that the person has answered.");
                        }
                    }
                }
            }
        }
    }

    async fn plan(&self, request: &Request, session: &Session) -> Result<Reply, ProviderError> {
        let person = Arc::clone(&self.person);
        let says = move |text: &str| person.tell(Event::Says(text.to_owned()));
        self.planner.plan(request, &says, session.cancel()).await
    }

    /// Takes a planned step, and says in words for the model how it went.
    async fn take_step(&self, step: Step, check: Check<'_>, reach: &mut Reach<'_>) -> After {
        match &step.action {
            Action::Done(summary) => return After::End(Outcome::Finished(summary.clone())),
            Action::AskUser(question) => {
                return match self.person.answer(question).await {
                    Some(answer) => After::worked(prompt::said(&answer)),
                    None => After::failed("The person did not want to answer."),
                };
            }
            Action::Wait(time) => {
                sleep(*time).await;
                return After::worked("Waited.");
            }
            _ => {}
        }
        let acts = reach.hands.is_some();
        match self.attempt(&step, check, reach).await {
            Taken::Done(_) => After::worked("Done. Check the effect."),
            Taken::Shown(_) if acts => After::worked("Shown to the person."),
            Taken::Shown(report) if report.for_the_user => After::worked(
                "Preview: shown to the person as a step only they may do. Continue as if they had done it.",
            ),
            Taken::Shown(_) => After::worked(
                "Preview: shown to the person and not carried out. Continue as if it had worked.",
            ),
            Taken::NotDone(refusal) => After::failed(refusal.for_model()),
            // Stopping drops the whole task wherever it is, so no step comes
            // back with this.
            Taken::Stopped => After::End(Outcome::Stopped),
        }
    }

    /// Checks a step, then shows it or carries it out.
    async fn attempt(&self, step: &Step, check: Check<'_>, reach: &mut Reach<'_>) -> Taken {
        let Check {
            number,
            screen,
            wishes,
            session,
            pauses,
            asked,
        } = check;
        let located = match locate(&step.action, screen) {
            Ok(located) => located,
            Err(problem) => return Taken::NotDone(Refusal::NoPlace(problem)),
        };
        let target = screen.target(located.element);
        let description = describe(&step.action, located.element, target.app);
        let mut report = StepReport {
            number,
            description: description.clone(),
            purpose: step.purpose.clone(),
            at: located.at,
            element: located.element.cloned(),
            would_ask: None,
            for_the_user: false,
        };

        let by_rules = self.settings.caution.apply(judge(&step.action, &target));
        let verdict = match by_rules {
            Verdict::Unsure => {
                let place = format!("app {:?}, window {:?}", target.app, target.window);
                self.consult(
                    &wishes.join("\nThen: "),
                    &description,
                    &step.purpose,
                    &place,
                )
                .await
            }
            verdict => verdict,
        };
        tracing::info!(number, ?verdict, "step checked");

        let (Some(hands), Some(movement)) = (reach.hands, located.movement) else {
            report.would_ask = match verdict {
                Verdict::Ask(risk) => Some(risk.reason()),
                _ => None,
            };
            report.for_the_user = verdict == Verdict::HandOver;
            self.show(&report).await;
            return Taken::Shown(report);
        };

        // What was looked at is what is there, unless the person has used the
        // computer since.
        let mut looked = pauses;
        match verdict {
            Verdict::Allow => {}
            Verdict::HandOver => return Taken::NotDone(Refusal::HandOver),
            Verdict::Ask(risk) => {
                if !self.may(description, risk.reason()).await {
                    return Taken::NotDone(Refusal::NotAllowed);
                }
                // The person read exactly what would happen and said yes,
                // after whatever they did before. Reaching for the mouse to
                // answer is not taking over.
                looked = session.pauses();
            }
            // `consult` never returns this. Doing nothing is the safe reading.
            Verdict::Unsure => return Taken::NotDone(Refusal::Unclear),
        }

        self.show(&report).await;
        // Showing takes time, and so does asking a model.
        if session.pauses() != looked {
            return Taken::NotDone(Refusal::TakenOver);
        }
        let start = Instant::now();
        let mut result = hands.act(&movement).await;
        if result == Err(PlatformError::NeedsControl) {
            // Asked once. After a no, the task goes on without.
            let Some(control) = reach.control.take() else {
                return Taken::NotDone(Refusal::NoControl);
            };
            let allowed = self
                .may(
                    "Use your mouse and keyboard for the rest of this task".to_owned(),
                    "the next step is not possible in the background",
                )
                .await;
            if !allowed {
                return Taken::NotDone(Refusal::KeepsControl);
            }
            reach.hands = Some(control);
            result = control.act(&movement).await;
        }
        match result {
            Ok(()) => {
                tracing::info!(number, ms = start.elapsed().as_millis() as u64, "acted");
                if let Some(asked) = asked {
                    // From the words being understood to the step being
                    // done. Asking a model or the person first takes longer.
                    tracing::info!(
                        ms = asked.elapsed().as_secs_f64() * 1000.0,
                        by_rules = by_rules == Verdict::Allow,
                        "instant command"
                    );
                }
                Taken::Done(report.description)
            }
            Err(error) => {
                tracing::info!(number, %error, "not done");
                Taken::NotDone(Refusal::Failed(error))
            }
        }
    }

    /// Asks the user for permission. No answer in time means no.
    async fn may(&self, step: String, reason: &'static str) -> bool {
        let confirmation = Confirmation {
            step,
            reason,
            time: self.settings.time_to_confirm,
        };
        timeout(confirmation.time, self.person.confirm(&confirmation)).await == Ok(true)
    }

    async fn show(&self, report: &StepReport) {
        self.desktop.point_out(report).await;
        self.person.tell(Event::Step(report.clone()));
    }

    /// Asks the Decider about a step the rules do not cover. Any problem
    /// means asking the user.
    async fn consult(&self, task: &str, step: &str, purpose: &str, place: &str) -> Verdict {
        let question = prompt::is_harmless(task, step, purpose, place);
        // Stopping drops this whole call, so it needs no token of its own.
        let never = sky_providers::CancellationToken::new();
        let decision = self
            .decider
            .decide(&self.settings.decider_model, &question, &never)
            .await;
        match decision {
            Ok(decision) => {
                self.person
                    .tell(Event::DeciderUsed(decision.usage, decision.timing));
                if decision.answer == prompt::ALLOW {
                    Verdict::Allow
                } else {
                    Verdict::Ask(Risk::Unclear)
                }
            }
            Err(error) => {
                tracing::warn!(%error, "the decider did not answer");
                Verdict::Ask(Risk::Unclear)
            }
        }
    }
}

/// How many times in a row this step was planned, counting this one.
fn repeats(last: &mut Option<(Action, u32)>, action: &Action) -> u32 {
    let count = match last {
        Some((previous, count)) if previous == action => *count + 1,
        _ => 1,
    };
    *last = Some((action.clone(), count));
    // Scrolling on and waiting longer are normal.
    if matches!(action, Action::Scroll { .. } | Action::Wait(_)) {
        1
    } else {
        count
    }
}

fn describe_changes(now: &Observation, before: Option<&Observation>) -> Vec<Input> {
    let mut news = Vec::new();
    for shot in now.changed_since(before) {
        news.push(Input::Text(format!(
            "Display {} now, {} by {} pixels:",
            shot.number, shot.map.width, shot.map.height
        )));
        news.push(Input::Jpeg(shot.jpeg.clone()));
    }
    if news.is_empty() {
        news.push(Input::Text(
            "The displays look the same as before.".to_owned(),
        ));
    }
    let list = now.list();
    if before.is_none_or(|before| before.list() != list) {
        news.push(Input::Text(list));
    }
    news
}

/// Models expect the result of a call right after it. Everything new goes with
/// it, or in a message from the user if there was no call.
fn add_turn(turns: &mut Vec<Turn>, results: &mut Vec<ToolResult>, news: &mut Vec<Input>) {
    let news = std::mem::take(news);
    if let Some(first) = results.first_mut() {
        first.content.extend(news);
        turns.push(Turn::ToolResults(std::mem::take(results)));
        return;
    }
    // After an interrupted plan there may be two messages in a row.
    if let Some(Turn::User(content)) = turns.last_mut() {
        content.extend(news);
    } else {
        turns.push(Turn::User(news));
    }
}

fn result(call: &ToolCall, text: String, failed: bool) -> ToolResult {
    ToolResult {
        call_id: call.id.clone(),
        content: vec![Input::Text(text)],
        failed,
    }
}

struct Located<'a> {
    at: Option<Point>,
    element: Option<&'a Element>,
    /// `None` for steps that only show something.
    movement: Option<Move>,
}

fn locate<'a>(action: &Action, screen: &'a Observation) -> Result<Located<'a>, String> {
    let find = |place: Option<Place>| place.map(|place| screen.locate(place)).transpose();
    let nowhere = |movement| Located {
        at: None,
        element: None,
        movement: Some(movement),
    };
    Ok(match action {
        Action::Click { kind, place } => {
            let (at, element) = screen.locate(*place)?;
            let (button, count) = match kind {
                ClickKind::Single => (MouseButton::Left, 1),
                ClickKind::Double => (MouseButton::Left, 2),
                ClickKind::Right => (MouseButton::Right, 1),
            };
            Located {
                at: Some(at),
                element,
                movement: Some(Move::Click {
                    at,
                    element: element.cloned(),
                    button,
                    count,
                }),
            }
        }
        Action::Drag { from, to } => {
            let (from, _) = screen.locate(*from)?;
            let (to, element) = screen.locate(*to)?;
            Located {
                at: Some(to),
                element,
                movement: Some(Move::Drag { from, to }),
            }
        }
        Action::Scroll {
            place,
            direction,
            steps,
        } => {
            let found = find(*place)?;
            let steps = i32::from(*steps);
            let (right, down) = match direction {
                Direction::Up => (0, -steps),
                Direction::Down => (0, steps),
                Direction::Left => (-steps, 0),
                Direction::Right => (steps, 0),
            };
            let at = found.map(|(at, _)| at);
            let element = found.and_then(|(_, element)| element);
            Located {
                at,
                element,
                movement: Some(Move::Scroll {
                    at,
                    element: element.cloned(),
                    right,
                    down,
                }),
            }
        }
        Action::Annotate { place, .. } => {
            let found = find(*place)?;
            Located {
                at: found.map(|(at, _)| at),
                element: found.and_then(|(_, element)| element),
                movement: None,
            }
        }
        Action::TypeText(text) => nowhere(Move::TypeText(text.clone())),
        Action::PressKeys { keys, .. } => nowhere(Move::PressKeys(keys.clone())),
        Action::OpenApp(name) => nowhere(Move::OpenApp(name.clone())),
        Action::FocusWindow(title) => nowhere(Move::FocusWindow(title.clone())),
        Action::Wait(_) | Action::AskUser(_) | Action::Done(_) => Located {
            at: None,
            element: None,
            movement: None,
        },
    })
}

/// Says exactly what a step does, for the user and the Decider.
fn describe(action: &Action, element: Option<&Element>, app: &str) -> String {
    let what = match element {
        Some(element) if element.label.is_empty() => format!("a {} without a name", element.role),
        Some(element) => format!("the {} “{}”", element.role, element.label),
        None => "a spot that has no name".to_owned(),
    };
    let place = if app.is_empty() {
        String::new()
    } else {
        format!(" in {app}")
    };
    match action {
        Action::Click { kind, .. } => {
            let verb = match kind {
                ClickKind::Single => "Click",
                ClickKind::Double => "Double-click",
                ClickKind::Right => "Right-click",
            };
            format!("{verb} {what}{place}")
        }
        Action::Drag { .. } => format!("Drag something to {what}{place}"),
        Action::Scroll { direction, .. } => {
            let direction = match direction {
                Direction::Up => "up",
                Direction::Down => "down",
                Direction::Left => "left",
                Direction::Right => "right",
            };
            format!("Scroll {direction}{place}")
        }
        Action::TypeText(text) => format!("Type “{text}”{place}"),
        Action::PressKeys { written, .. } => format!("Press {written}{place}"),
        Action::OpenApp(name) => format!("Open {name}"),
        Action::FocusWindow(title) => format!("Switch to the window “{title}”"),
        Action::Annotate { text, .. } => format!("Note: {text}"),
        Action::Wait(time) => format!("Wait {:.1} seconds", time.as_secs_f64()),
        Action::AskUser(question) => question.clone(),
        Action::Done(summary) => summary.clone(),
    }
}
