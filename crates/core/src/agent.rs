//! The loop: look, plan, check, act, and look again.

use std::{
    future::pending,
    mem,
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

use serde::Serialize;
use sky_platform::{
    Element, Key, MouseButton, OpenWindow, PlatformError, Point, WindowContents, WindowId,
};
use sky_providers::{
    Decider, Input, Planner, ProviderError, Question, Reply, Request, Stop, Timing, ToolCall,
    ToolResult, Turn, Usage,
};
use tokio::time::{self, sleep, timeout};

use crate::{
    Caution, Glance, Observation, Risk, Session, Target, Verdict,
    action::{Action, ClickKind, Direction, Place, Shape, Step, parse, tools},
    follow::{self, Follow, Followed, Surroundings, may_have_done},
    gate::{asks_for_a_secret, judge, starts_things, trick_at},
    names, prompt, screen,
    session::now,
};

/// Room for the model to think as well as answer.
const REPLY_TOKENS: u32 = 16_000;
/// A model that keeps making invalid calls will not get better.
const MOST_MISTAKES: u32 = 5;
/// The same step again and again gets nowhere.
const MOST_REPEATS: u32 = 3;
const MOST_REPEATS_IN_A_PREVIEW: u32 = 10;
/// Steps from one reply. More would be a model that does not look where it
/// is going.
const MOST_AT_ONCE: usize = 5;
/// Replies for each step that a task may have. A model that needs more only
/// costs money.
const MOST_REPLIES: u32 = 2;
/// How often Sky-Dev looks whether a step of a guide was done. No picture is
/// taken for that.
const TICK: Duration = Duration::from_millis(150);
/// How long a control may take to appear that a step before it brings up.
const TIME_TO_APPEAR: Duration = Duration::from_secs(3);
const LOOK_AGAIN: Duration = Duration::from_millis(300);
/// How long an app may take to open after the step that opens it. What comes up
/// later has nothing to do with it.
const TIME_TO_OPEN: Duration = Duration::from_secs(20);
/// How often Sky-Dev looks whether the user is back from another app.
const LOOK_FOR_THEM: Duration = Duration::from_millis(500);
/// While the system asks for a password, it hides the screen. The user needs a
/// moment to type it.
const TIME_TO_SEE_AGAIN: Duration = Duration::from_secs(30);
const SKIPPED: &str = "Not done: a step before it in the same reply was not done.";
const NEW_WISH: &str = "Not done: the person has just said something new.";
/// Completes "Careful: …" for a step that only a model has doubts about.
const DOUBT: &str = "this may be hard to undo, or may not belong to what you asked for";

/// Looks at the computer, and draws on it.
#[async_trait::async_trait]
pub trait Desktop: Send + Sync {
    async fn observe(&self) -> Result<Observation, PlatformError>;

    /// The window that a click at a point would reach, with nothing in it but
    /// the control there. An observation does not know about everything that a
    /// picture shows: a menu may lie over the control that it names.
    async fn what_is_at(&self, _at: Point) -> Result<WindowContents, PlatformError> {
        Err(PlatformError::NoWindow)
    }

    /// Shows the user where a step happens, or would happen. One that is shown
    /// again takes its own place.
    async fn point_out(&self, report: &StepReport);

    /// What has become of what is pointed out. What is drawn moves along.
    async fn glance(&self) -> Glance {
        Glance::default()
    }

    /// The window that the user worked in before they used one of Sky-Dev's
    /// own. `None` if nobody knows.
    async fn behind_the_bar(&self) -> Option<OpenWindow> {
        None
    }

    /// Every window that is open, so that a new one can be told from them.
    async fn open_windows(&self) -> Vec<WindowId> {
        Vec::new()
    }

    /// Takes everything off the screen that was pointed out.
    async fn wipe(&self) {}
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

    /// Asks the user to do something that only they may do, such as entering a
    /// password. There is nowhere to type it but in the app that wants it.
    /// `perhaps` says that it may be no such thing, only a question about a
    /// password.
    async fn hand_over(&self, request: &str, perhaps: bool) -> HandedBack;

    fn tell(&self, event: Event);
}

/// What the user says when something was left to them. They choose one of these,
/// so that nobody types a password here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandedBack {
    Done,
    Yes,
    No,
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

/// What there is to do, for a picture that says it without words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Deed {
    Click,
    DoubleClick,
    RightClick,
    Drag,
    Scroll,
    Type,
    Press,
    Open,
}

impl Move {
    const fn deed(&self) -> Deed {
        match self {
            Self::Click { count: 2.., .. } => Deed::DoubleClick,
            Self::Click {
                button: MouseButton::Right,
                ..
            } => Deed::RightClick,
            Self::Click { .. } => Deed::Click,
            Self::Drag { .. } => Deed::Drag,
            Self::Scroll { .. } => Deed::Scroll,
            Self::TypeText(_) => Deed::Type,
            Self::PressKeys(_) => Deed::Press,
            Self::OpenApp(_) | Self::FocusWindow(_) => Deed::Open,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Confirmation {
    /// Exactly what would happen, and to what.
    pub step: String,
    pub reason: &'static str,
    pub time: Duration,
    /// Nothing happens after a yes. The user is only shown how to do it.
    pub only_shows: bool,
}

/// What the user gets to see of a step.
#[derive(Debug, Clone, PartialEq)]
pub struct StepReport {
    /// Counts what is done. Something that is only explained has the number of
    /// the step before it.
    pub number: u32,
    pub description: String,
    pub purpose: String,
    /// Where on the screen, if it is one place.
    pub at: Option<Point>,
    /// The control at that place.
    pub element: Option<Element>,
    /// Where something is dragged from.
    pub from: Option<Point>,
    /// `None` if nothing is to be done, only something to be seen.
    pub deed: Option<Deed>,
    pub annotation: Option<Annotation>,
    /// Why Sky-Dev would ask first in a preview, or tells the user to be
    /// careful in a guide. Begins in the middle of a sentence.
    pub would_ask: Option<&'static str>,
    /// In a preview or a guide: about a password or a code, which is the
    /// user's alone.
    pub for_the_user: bool,
}

/// Something a model points out or explains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annotation {
    pub shape: Shape,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Looking,
    Planning,
    /// A piece of what the model says while it plans.
    Says(String),
    /// A step with the number of the last one is the same step, shown anew.
    Step(StepReport),
    /// In a guide: the step can be seen, and Sky-Dev waits for the user to do
    /// it.
    YourTurn,
    /// In a guide: the user is in another app, and Sky-Dev waits for them.
    Away,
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
    /// The user was away for this long in the middle of a guide.
    NobodyThere(Duration),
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
    /// Instead of answering, the user has said something new.
    NewWish,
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
                "Not done: only the person may enter passwords and codes. Use ask_user to ask them to enter it in the app themselves. Never ask them to tell you."
            }
            Self::NotAllowed => {
                "Not done: the person did not allow this. Do not try to reach the same result another way."
            }
            Self::Unclear => "Not done.",
            Self::NewWish => NEW_WISH,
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
    Shown(Box<StepReport>),
    NotDone(Refusal),
    Stopped,
}

#[derive(Clone)]
pub enum Mode {
    /// Plans and shows. There is nothing here that could act.
    Preview,
    /// Shows the user one step after the other, and waits until they have done
    /// it. There is nothing here that could act either.
    Guide,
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
    /// A guide ends after this long without any sign of the user.
    pub patience: Duration,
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
    /// `None` in a preview and in a guide.
    hands: Option<&'a Arc<dyn Hands>>,
    /// What the user can still allow.
    control: Option<&'a Arc<dyn Hands>>,
    /// What a guide has told the user to be careful about.
    warned: Vec<Risk>,
    /// What the earlier steps of the same reply have done to which control.
    used: Vec<(u32, Deed)>,
    /// How many things the user was shown that are done. They count along.
    deeds: u32,
    /// The user has just done or said something about the task, so they are
    /// where it goes on. True for the next look, and for no other.
    in_touch: bool,
    here: Here,
    /// When the last step of a guide was over.
    done_at: Option<Instant>,
    /// An earlier step of the same reply was for typing.
    typed: bool,
    /// The last step was left to the user, because it is about a password or a
    /// code.
    handed_over: bool,
    /// What the user has just answered, with the question. It belongs to what
    /// they want.
    said: Option<String>,
    /// What they have just allowed. Any other step forgets it.
    allowed: Option<Command>,
}

/// A command that the user has read and allowed, and that Enter has not started
/// yet.
struct Command {
    app: String,
    text: String,
}

impl Command {
    /// `None` for a step that types nothing, or that presses Enter itself.
    fn typed(action: &Action, target: &Target) -> Option<Self> {
        let (Action::TypeText(text)
        | Action::Fill {
            text: Some(text), ..
        }) = action
        else {
            return None;
        };
        (!text.contains('\n')).then(|| Self {
            app: target.app.to_owned(),
            text: text.trim().to_owned(),
        })
    }

    /// Whether a step does no more than start it.
    fn is_started_by(&self, action: &Action, target: &Target) -> bool {
        let is_enter =
            matches!(action, Action::PressKeys { keys, .. } if keys.as_slice() == [Key::Enter]);
        // A line shows whether it still holds the same.
        let there = target.focused.and_then(|line| line.value.as_deref());
        is_enter
            && target.app == self.app
            && (!starts_things(target) || there.is_some_and(|there| there.trim() == self.text))
    }
}

/// Where a guide goes on: in the window that was looked at last, and in every
/// one that has come up since then by itself. The step before has brought that
/// one, and some apps take their time.
#[derive(Debug, Default)]
struct Here {
    windows: Vec<OpenWindow>,
    /// How often the task had been paused at the last look. Nobody knows what
    /// the user did during a pause.
    pauses: u64,
}

impl Here {
    fn is_on(&mut self, screen: &Observation, pauses: u64) {
        if let Some(front) = screen.in_front() {
            self.windows = vec![front];
        }
        self.pauses = pauses;
    }

    /// Whether the user is there, with this window in front.
    fn has(&mut self, front: &OpenWindow, session: &Session) -> bool {
        let is_known = |known: &OpenWindow| follow::are_of_one_app(known, front);
        if self.windows.is_empty() || self.windows.iter().any(is_known) {
            return true;
        }
        let by_itself = session.pauses() == self.pauses && !session.has_begun();
        if by_itself {
            tracing::info!("a step has brought up another app");
            self.windows.push(front.clone());
        }
        by_itself
    }
}

/// What came of asking for permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Permission {
    Yes,
    /// Or no answer in time.
    No,
    /// The user has said something else instead.
    NewWish,
}

/// What a step is checked against.
struct Check<'a> {
    screen: &'a Observation,
    /// What the model saw when it planned the step.
    planned: &'a Observation,
    /// The step before was planned in the same reply, and it was done.
    follows: bool,
    /// How often in a row this step was planned, counting this time.
    times: u32,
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

/// A step of a guide, from when it is shown.
struct Led<'a> {
    report: StepReport,
    movement: Move,
    spots: Surroundings,
    screen: &'a Observation,
    times: u32,
    session: &'a Session,
    here: &'a mut Here,
    /// When the step before was over.
    done_at: Option<Instant>,
}

/// A question to the Decider that is not answered yet.
type Asked<'a> = Pin<Box<dyn Future<Output = bool> + Send + 'a>>;

/// Where a step happens and what is there, which is what it is judged by.
struct Aim {
    at: Option<Point>,
    element: Option<Element>,
    /// Where something is dragged from, and the control there.
    from: Option<(Point, Option<Element>)>,
    /// The window there, if it had to be asked for.
    inside: Option<OpenWindow>,
    app: String,
    window: String,
    /// The control that has the keyboard.
    focused: Option<Element>,
    /// `None` for steps that only show something.
    movement: Option<Move>,
}

/// One place of a step.
struct Spot {
    at: Point,
    element: Option<Element>,
    /// The window there, if it had to be asked for.
    inside: Option<OpenWindow>,
}

impl Reach<'_> {
    /// The number of a step if it is shown next. An explanation has the number
    /// of the step before it.
    fn number_of(&self, action: &Action) -> u32 {
        self.deeds + u32::from(action.is_a_deed())
    }
}

impl Aim {
    /// A step without a place, such as a key press.
    fn at_nothing(screen: &Observation) -> Self {
        let target = screen.target(None);
        Self {
            at: None,
            element: None,
            from: None,
            inside: None,
            app: target.app.to_owned(),
            window: target.window.to_owned(),
            focused: target.focused.cloned(),
            movement: None,
        }
    }

    fn at(screen: &Observation, spot: Spot) -> Self {
        let mut aim = Self::at_nothing(screen);
        if let Some(inside) = &spot.inside {
            aim.app.clone_from(&inside.app);
            aim.window.clone_from(&inside.title);
        }
        Self {
            at: Some(spot.at),
            element: spot.element,
            inside: spot.inside,
            ..aim
        }
    }

    fn target(&self) -> Target<'_> {
        Target {
            app: &self.app,
            window: &self.window,
            element: self.element.as_ref(),
            focused: self.focused.as_ref(),
        }
    }

    fn report(&self, number: u32, step: &Step, description: String) -> StepReport {
        StepReport {
            number,
            description,
            purpose: step.purpose.clone(),
            at: self.at,
            element: self.element.clone(),
            from: self.from.as_ref().map(|(from, _)| *from),
            deed: self.movement.as_ref().map(Move::deed),
            annotation: match &step.action {
                Action::Annotate { shape, text, .. } => Some(Annotation {
                    shape: *shape,
                    text: text.clone(),
                }),
                _ => None,
            },
            would_ask: None,
            for_the_user: false,
        }
    }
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
            screen: &screen,
            planned: &screen,
            follows: false,
            times: 1,
            wishes: &[said.to_owned()],
            session,
            pauses,
            asked: Some(asked),
        };
        self.attempt(&step, check, &mut self.reach()).await
    }

    fn reach(&self) -> Reach<'_> {
        let (hands, control) = match &self.mode {
            Mode::Preview | Mode::Guide => (None, None),
            Mode::Control(hands) => (Some(hands), None),
            Mode::Background { hands, control } => (Some(hands), control.as_ref()),
        };
        Reach {
            hands,
            control,
            warned: Vec::new(),
            used: Vec::new(),
            deeds: 0,
            in_touch: true,
            here: Here::default(),
            done_at: None,
            typed: false,
            handed_over: false,
            said: None,
            allowed: None,
        }
    }

    async fn work(&self, task: &str, session: &Session) -> Outcome {
        let guides = matches!(self.mode, Mode::Guide);
        let mut request = Request {
            model: self.settings.planner_model.clone(),
            system: prompt::system(&self.mode),
            turns: Vec::new(),
            tools: tools(guides),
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
        let mut replies = 0;
        let mut mistakes = 0;
        let mut last_step: Option<(Action, u32)> = None;
        let mut last_explanation: Option<(Action, u32)> = None;
        // The user has said something that the model does not know yet.
        let mut is_new = true;

        loop {
            session.until_running().await;
            for wish in session.take_instructions() {
                news.push(Input::Text(format!(
                    "{} (This replaces your plan where they differ.)",
                    prompt::said(&wish)
                )));
                wishes.push(wish);
                is_new = true;
            }
            if guides && !mem::take(&mut reach.in_touch) && !is_new {
                self.until_they_are_back(&mut reach.here, session).await;
                if session.alone_for() >= self.settings.patience {
                    return Outcome::NobodyThere(self.settings.patience);
                }
            }

            let pauses = session.pauses();
            self.person.tell(Event::Looking);
            // What the user does from now on may already be the next step.
            session.forget_input();
            let mut now = match self.look(seen.is_some()).await {
                Ok(now) => now,
                Err(error) => return Outcome::ScreenFailed(error),
            };
            if mem::take(&mut is_new) {
                now.pointer = session.take_pointer().or(now.pointer);
                news.extend(self.pointed_at(&now).await.map(Input::Text));
            }
            news.extend(describe_changes(&now, seen.as_ref()));
            // The same step again is only hopeless if it changed nothing: some
            // pages have to be turned more than once.
            let moved = seen.as_ref().is_some_and(|before| now.differs_from(before));
            if moved && !guides {
                last_step = None;
                last_explanation = None;
            }
            reach.here.is_on(&now, pauses);
            add_turn(&mut request.turns, &mut results, &mut news);
            let current = seen.insert(now);

            if replies == self.settings.most_steps * MOST_REPLIES {
                return Outcome::TooManySteps(steps);
            }
            replies += 1;
            self.person.tell(Event::Planning);
            let reply = tokio::select! {
                biased;
                // The new wish makes this plan pointless.
                () = session.until_instructed() => continue,
                reply = self.plan(&request, session) => reply,
                // Never comes to an end.
                () = self.keep_track(&mut reach.here, session) => continue,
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
            // Whether the model has not seen yet what its steps did.
            let mut unseen = false;
            reach.used.clear();
            reach.typed = false;
            for (index, call) in calls.iter().enumerate() {
                if index == MOST_AT_ONCE {
                    skip = Some("Not done: at most five tools in one reply.");
                }
                if let Some(reason) = skip {
                    results.push(result(call, reason.to_owned(), true));
                    continue;
                }
                let step = match parse(call, guides) {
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
                let alone = matches!(step.action, Action::Done(_) | Action::AskUser { .. });
                if unseen && alone {
                    let reason =
                        "Not done: call this tool alone, once you have seen what your steps did.";
                    results.push(result(call, reason.to_owned(), true));
                    skip = Some(SKIPPED);
                    continue;
                }
                session.until_running().await;
                // A place in a picture is only good for as long as the picture
                // is, and in a guide the user has the mouse.
                let may_be_wrong = guides
                    && step.action.uses_pixels()
                    && (session.pauses() != pauses || session.has_input());
                // The steps before may have changed what is there, so this
                // one is judged by a fresh look. A preview changes nothing.
                if unseen && (reach.hands.is_some() || guides) || may_be_wrong {
                    if guides && !mem::take(&mut reach.in_touch) {
                        self.until_they_are_back(&mut reach.here, session).await;
                    }
                    let paused = session.pauses();
                    session.looks_again();
                    if guides {
                        self.person.tell(Event::Looking);
                    }
                    let fresh = match self.look(true).await {
                        Ok(fresh) => fresh,
                        Err(error) => return Outcome::ScreenFailed(error),
                    };
                    reach.here.is_on(&fresh, paused);
                    let moved = fresh.changed_since(Some(model_saw)).next().is_some();
                    if moved && step.action.uses_pixels() {
                        let reason = "Not done: the screen has changed since your picture, so the place may be wrong. Look at the new picture.";
                        results.push(result(call, reason.to_owned(), true));
                        skip = Some(SKIPPED);
                        continue;
                    }
                    if !guides && fresh.differs_from(now.as_ref().unwrap_or(model_saw)) {
                        last_step = None;
                        last_explanation = None;
                    }
                    now = Some(fresh);
                }
                // In a guide, saying it again is right while the user is not
                // there yet. An explanation before each step does not make it
                // another step.
                let explains = matches!(step.action, Action::Annotate { .. });
                let last = if explains {
                    &mut last_explanation
                } else {
                    &mut last_step
                };
                let times = repeats(last, &step.action);
                // In a preview nothing ever changes, and some pages have to be
                // turned more than once.
                let most = if reach.hands.is_some() {
                    MOST_REPEATS
                } else {
                    MOST_REPEATS_IN_A_PREVIEW
                };
                if times >= most && !guides {
                    return Outcome::Stuck;
                }
                // Finishing is always possible.
                if !matches!(step.action, Action::Done(_)) {
                    if steps == self.settings.most_steps {
                        return Outcome::TooManySteps(steps);
                    }
                    steps += 1;
                }
                mistakes = 0;
                let after = if session.has_instructions() {
                    After::failed(NEW_WISH)
                } else {
                    let check = Check {
                        screen: now.as_ref().unwrap_or(model_saw),
                        planned: model_saw,
                        follows: unseen,
                        times,
                        wishes: &wishes,
                        session,
                        pauses,
                        asked: None,
                    };
                    self.take_step(step, check, &mut reach).await
                };
                wishes.extend(reach.said.take());
                match after {
                    After::End(outcome) => return outcome,
                    After::Result { text, failed } => {
                        results.push(result(call, text, failed));
                        unseen |= !explains;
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

    /// Looks at the screen. `again` if that has worked before: then it is
    /// tried for a while, because the system may only hide the screen for a
    /// moment.
    async fn look(&self, again: bool) -> Result<Observation, PlatformError> {
        let start = time::Instant::now();
        loop {
            let looked = self.desktop.observe().await;
            let may_pass = matches!(
                looked,
                Err(PlatformError::System { .. } | PlatformError::TimedOut(_))
            );
            // In a guide it is the user who enters the password, and they may
            // have to find it first.
            let most = if matches!(self.mode, Mode::Guide) {
                self.settings.patience
            } else {
                TIME_TO_SEE_AGAIN
            };
            if !(again && may_pass) || start.elapsed() >= most {
                return looked;
            }
            tracing::info!("could not look at the screen, trying again");
            sleep(LOOK_AGAIN).await;
        }
    }

    /// What the user does in another app is their own business, so a guide does
    /// not look at it. Waits until they are back where it goes on, or have
    /// something to say.
    async fn until_they_are_back(&self, here: &mut Here, session: &Session) {
        let mut told = false;
        loop {
            session.until_running().await;
            let is_back = here.windows.is_empty() || self.is_here(here, session).await;
            session.set_elsewhere(!is_back);
            if is_back
                || session.has_instructions()
                || session.alone_for() >= self.settings.patience
            {
                return;
            }
            if !told {
                told = true;
                self.person.tell(Event::Away);
            }
            sleep(LOOK_FOR_THEM).await;
        }
    }

    /// Whether the user is where the guide goes on. As long as nobody can tell,
    /// they are not.
    async fn is_here(&self, here: &mut Here, session: &Session) -> bool {
        let glance = self.desktop.glance().await;
        session.last_used(glance.last_input);
        // While the bar has the keyboard, the window behind it counts.
        let front = match glance.front {
            Some(front) => Some(front),
            None => self.desktop.behind_the_bar().await,
        };
        front.is_some_and(|front| here.has(&front, session))
    }

    /// Notes what comes up by itself while the model plans a guide. By the time
    /// that it has a plan, the user may have clicked there. Never returns.
    async fn keep_track(&self, here: &mut Here, session: &Session) {
        if !matches!(self.mode, Mode::Guide) {
            pending::<()>().await;
        }
        loop {
            sleep(LOOK_FOR_THEM).await;
            if !session.is_paused() {
                self.is_here(here, session).await;
            }
        }
    }

    /// Returns when there has been no sign of the user for too long. Only a
    /// guide depends on them being there.
    async fn until_nobody_is_there(&self, session: &Session) {
        if !matches!(self.mode, Mode::Guide) {
            pending::<()>().await;
        }
        loop {
            let left = self.settings.patience.saturating_sub(session.alone_for());
            if left.is_zero() {
                return;
            }
            sleep(left).await;
        }
    }

    /// Says what the user points at, so that a model knows what they mean by
    /// "this" and "here".
    async fn pointed_at(&self, screen: &Observation) -> Option<String> {
        if screen.one_window {
            return None;
        }
        match self.desktop.what_is_at(screen.pointer?).await {
            // They have just used the bar, and the pointer is still there.
            Err(PlatformError::OwnWindow) => None,
            there => screen.pointed_at(there.ok().as_ref()),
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
            Action::AskUser { question, private } => {
                reach.in_touch = true;
                let is_theirs = mem::take(&mut reach.handed_over) || *private;
                let session = check.session;
                let answer = tokio::select! {
                    biased;
                    // Whoever types where the cursor is has answered as well.
                    () = session.until_instructed() => return After::failed(NEW_WISH),
                    () = self.until_nobody_is_there(session) => {
                        return After::End(Outcome::NobodyThere(self.settings.patience));
                    },
                    answer = self.ask(question, is_theirs) => answer,
                };
                return match answer {
                    Ok(answer) => {
                        let after = After::worked(prompt::said(&answer));
                        reach.said = Some(prompt::answered(question, &answer));
                        after
                    }
                    Err(after) => after,
                };
            }
            Action::Wait(time) => {
                sleep(*time).await;
                return After::worked("Waited.");
            }
            _ => {}
        }
        if matches!(self.mode, Mode::Guide) {
            return self.lead(&step, check, reach).await;
        }
        match self.attempt(&step, check, reach).await {
            Taken::Done(_) => {
                // What they are asked from now on is about something else.
                reach.handed_over = false;
                After::worked("Done. Check the effect.")
            }
            Taken::Shown(report) if report.deed.is_none() => After::worked("Shown to the person."),
            Taken::Shown(report) if report.for_the_user => After::worked(
                "Preview: shown to the person as a step only they may do. Continue as if they had done it.",
            ),
            Taken::Shown(_) => After::worked(
                "Preview: shown to the person and not carried out. Continue as if it had worked.",
            ),
            Taken::NotDone(refusal) => {
                // Also if the field was only recognised at the last moment.
                reach.handed_over |= matches!(
                    refusal,
                    Refusal::HandOver | Refusal::Failed(PlatformError::PasswordField)
                );
                After::failed(refusal.for_model())
            }
            // Stopping drops the whole task wherever it is, so no step comes
            // back with this.
            Taken::Stopped => After::End(Outcome::Stopped),
        }
    }

    /// Asks the user something, and returns what they say. `is_theirs` if it is
    /// about a password or a code: then they enter it themselves, and Sky-Dev
    /// only hears that they have. The error is what the model hears otherwise.
    async fn ask(&self, question: &str, is_theirs: bool) -> Result<String, After> {
        if !is_theirs && !asks_for_a_secret(question) {
            let answer = self.person.answer(question).await;
            return answer.ok_or_else(|| After::failed("The person did not want to answer."));
        }
        match self.person.hand_over(question, !is_theirs).await {
            HandedBack::Done => Err(After::worked(
                "The person says that they have done it. Check the screen.",
            )),
            HandedBack::No if is_theirs => Err(After::failed("The person did not want to do it.")),
            HandedBack::No => Ok("No.".to_owned()),
            HandedBack::Yes => Ok("Yes.".to_owned()),
        }
    }

    /// Works out where a step happens. `planned` is what the model saw then, if
    /// others may have been taken since. The error is written for the model.
    async fn aim(
        &self,
        action: &Action,
        screen: &Observation,
        planned: Option<&Observation>,
    ) -> Result<Aim, String> {
        let nothing = |movement| {
            let nothing = Aim::at_nothing(screen);
            Ok(Aim {
                movement,
                ..nothing
            })
        };
        let place = match action {
            Action::Drag { from, to } => {
                let from = self.spot(from, screen, planned).await?;
                let mut aim = Aim::at(screen, self.spot(to, screen, planned).await?);
                for control in [&from.element, &aim.element].into_iter().flatten() {
                    screen::usable(control)?;
                }
                aim.movement = aim.at.map(|to| Move::Drag { from: from.at, to });
                aim.from = Some((from.at, from.element));
                return Ok(aim);
            }
            Action::TypeText(text) => return nothing(Some(Move::TypeText(text.clone()))),
            Action::PressKeys { keys, .. } => {
                return nothing(Some(Move::PressKeys(keys.clone())));
            }
            Action::OpenApp(name) => return nothing(Some(Move::OpenApp(name.clone()))),
            Action::FocusWindow(title) => {
                return nothing(Some(Move::FocusWindow(title.clone())));
            }
            Action::Wait(_) | Action::AskUser { .. } | Action::Done(_) => return nothing(None),
            Action::Click { .. }
            | Action::Scroll { .. }
            | Action::Fill { .. }
            | Action::Annotate { .. } => action.place(),
        };
        let mut aim = match place {
            Some(place) => Aim::at(screen, self.spot(place, screen, planned).await?),
            None => Aim::at_nothing(screen),
        };
        // One that cannot be used can still be explained.
        if let Some(control) = &aim.element
            && !matches!(action, Action::Annotate { .. })
        {
            screen::usable(control)?;
        }
        aim.movement = match (action, aim.at) {
            (Action::Click { kind, .. }, Some(at)) => {
                let (button, count) = match kind {
                    ClickKind::Single => (MouseButton::Left, 1),
                    ClickKind::Double => (MouseButton::Left, 2),
                    ClickKind::Right => (MouseButton::Right, 1),
                };
                Some(Move::Click {
                    at,
                    element: aim.element.clone(),
                    button,
                    count,
                })
            }
            (
                Action::Scroll {
                    direction, steps, ..
                },
                at,
            ) => {
                let steps = i32::from(*steps);
                let (right, down) = match direction {
                    Direction::Up => (0, -steps),
                    Direction::Down => (0, steps),
                    Direction::Left => (-steps, 0),
                    Direction::Right => (steps, 0),
                };
                Some(Move::Scroll {
                    at,
                    element: aim.element.clone(),
                    right,
                    down,
                })
            }
            (Action::Fill { text, .. }, _) => {
                // Whoever types without a place in mind types where the
                // keyboard is.
                if aim.at.is_none() {
                    aim.element = aim.focused.clone();
                    aim.at = aim.element.as_ref().map(|field| field.bounds.center());
                }
                Some(Move::TypeText(text.clone().unwrap_or_default()))
            }
            _ => None,
        };
        Ok(aim)
    }

    /// One place, and what is there right now.
    async fn spot(
        &self,
        place: &Place,
        screen: &Observation,
        planned: Option<&Observation>,
    ) -> Result<Spot, String> {
        let (at, element) = screen.locate(place, planned)?;
        let listed = Spot {
            at,
            element: element.cloned(),
            inside: None,
        };
        // What covers a window in the background does not matter.
        if screen.one_window || !matches!(place, Place::Pixel { .. }) {
            return Ok(listed);
        }
        // A page or a window is around everything that is in it, and says
        // nothing about this spot.
        let is_around_it = |element: &Element, roles: &[&str]| roles.contains(&element.role);
        let tells = |element: &Element| !is_around_it(element, &["window", "document"]);
        let Ok(there) = self.desktop.what_is_at(at).await else {
            return Ok(Spot {
                element: listed.element.filter(tells),
                ..listed
            });
        };
        let same_window = screen
            .window
            .as_ref()
            .is_some_and(|window| window.window == there.window);
        let listed = listed
            .element
            .filter(|element| same_window && !is_around_it(element, &["group", "status bar"]));
        let element = there.elements.into_iter().next().or(listed).filter(tells);
        Ok(Spot {
            at,
            element,
            inside: Some(OpenWindow {
                id: there.window,
                app: there.app,
                title: there.title,
            }),
        })
    }

    /// Checks a step, then shows it or carries it out.
    async fn attempt(&self, step: &Step, check: Check<'_>, reach: &mut Reach<'_>) -> Taken {
        let Check {
            screen,
            wishes,
            session,
            pauses,
            asked,
            ..
        } = check;
        let aim = match self.aim(&step.action, screen, None).await {
            Ok(aim) => aim,
            Err(problem) => return Taken::NotDone(Refusal::NoPlace(problem)),
        };
        let target = aim.target();
        let number = reach.number_of(&step.action);
        let app = names::of_app(target.app, target.window);
        let description = describe(&step.action, &aim, app);
        let mut report = aim.report(number, step, description.clone());

        // One question is enough for a command: typing it, and Enter.
        let allowed = reach.allowed.take();
        let starts_it = allowed.is_some_and(|it| it.is_started_by(&step.action, &target));
        let command = Command::typed(&step.action, &target);
        let by_rules = match self.settings.caution.apply(judge(&step.action, &target)) {
            Verdict::Ask(Risk::Shell) if starts_it => Verdict::Allow,
            verdict => verdict,
        };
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

        let (Some(hands), Some(movement)) = (reach.hands, aim.movement) else {
            report.would_ask = match verdict {
                Verdict::Ask(risk) => Some(risk.reason()),
                _ => None,
            };
            report.for_the_user = verdict == Verdict::HandOver;
            reach.deeds = number;
            self.show(&report).await;
            return Taken::Shown(Box::new(report));
        };

        // What was looked at is what is there, unless the person has used the
        // computer since.
        let mut looked = pauses;
        match verdict {
            Verdict::Allow => {}
            Verdict::HandOver => return Taken::NotDone(Refusal::HandOver),
            Verdict::Ask(risk) => {
                match self.may(session, description, risk.reason(), false).await {
                    Permission::Yes => {}
                    Permission::No => return Taken::NotDone(Refusal::NotAllowed),
                    Permission::NewWish => return Taken::NotDone(Refusal::NewWish),
                }
                // The person read exactly what would happen and said yes,
                // after whatever they did before. Reaching for the mouse to
                // answer is not taking over.
                looked = session.pauses();
            }
            // `consult` never returns this. Doing nothing is the safe reading.
            Verdict::Unsure => return Taken::NotDone(Refusal::Unclear),
        }

        reach.deeds = number;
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
                    session,
                    "Use your mouse and keyboard for the rest of this task".to_owned(),
                    "the next step is not possible in the background",
                    false,
                )
                .await;
            match allowed {
                Permission::Yes => {}
                Permission::No => return Taken::NotDone(Refusal::KeepsControl),
                Permission::NewWish => {
                    // They have not said no.
                    reach.control = Some(control);
                    return Taken::NotDone(Refusal::NewWish);
                }
            }
            reach.hands = Some(control);
            result = control.act(&movement).await;
        }
        match result {
            Ok(()) => {
                reach.allowed = command.filter(|_| verdict == Verdict::Ask(Risk::Shell));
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
                tracing::info!(number, error = error.for_log(), "not done");
                Taken::NotDone(Refusal::Failed(error))
            }
        }
    }

    /// Shows the user a step of a guide, and waits until they have done it.
    async fn lead(&self, step: &Step, check: Check<'_>, reach: &mut Reach<'_>) -> After {
        let session = check.session;
        let fresh = self.look_for(&step.action, &check, &mut reach.here).await;
        let screen = fresh.as_ref().unwrap_or(check.screen);
        let aim = match self.aim(&step.action, screen, Some(check.planned)).await {
            Ok(aim) => aim,
            Err(problem) => return After::failed(Refusal::NoPlace(problem).for_model()),
        };
        // Which app it is can be seen: that is where the step is drawn.
        let number = reach.number_of(&step.action);
        let mut report = aim.report(number, step, describe(&step.action, &aim, ""));
        let Some(movement) = aim.movement.clone() else {
            // Whoever is told where a switch is will use it.
            report.would_ask = trick_at(&aim.target()).map(Risk::reason);
            self.show(&report).await;
            return After::worked("Shown to the person.");
        };
        if let Some(now) = &aim.element {
            // An earlier step of this reply may have been about it. What the
            // model saw was before that one.
            let use_of_it = (now.id, movement.deed());
            // A step before it may have changed this control as well. Only what
            // the user has done themselves is done.
            let may_be_theirs = || {
                !check.follows
                    || reach.typed && matches!(movement, Move::TypeText(_))
                    || session.with_input(|input| (may_have_done(&movement, now, input), 0))
            };
            let planned = check
                .planned
                .element(now.id)
                .filter(|_| !reach.used.contains(&use_of_it) && may_be_theirs());
            if follow::is_done(&movement, planned, now) {
                session.with_input(|input| ((), follow::used_by(&movement, now, input)));
                return After::worked("The person has already done this step.");
            }
            reach.used.push(use_of_it);
        }

        let target = aim.target();
        let allowed = reach.allowed.take();
        let starts_it = allowed.is_some_and(|it| it.is_started_by(&step.action, &target));
        let verdict = match judge(&step.action, &target) {
            // They have seen the warning with the command itself.
            Verdict::Ask(Risk::Shell) if starts_it => Verdict::Allow,
            verdict => verdict,
        };
        tracing::info!(number, ?verdict, "step checked");
        report.for_the_user = verdict == Verdict::HandOver;
        if let Verdict::Ask(risk) = verdict {
            if risk.is_a_common_trick() {
                match self
                    .may(session, report.description.clone(), risk.reason(), true)
                    .await
                {
                    Permission::Yes => {
                        reach.in_touch = true;
                        reach.allowed =
                            Command::typed(&step.action, &target).filter(|_| risk == Risk::Shell);
                    }
                    Permission::No => return After::failed(Refusal::NotAllowed.for_model()),
                    Permission::NewWish => return After::failed(NEW_WISH),
                }
            }
            if risk != Risk::Unclear && !(risk.is_common() && reach.warned.contains(&risk)) {
                report.would_ask = Some(risk.reason());
                reach.warned.push(risk);
            }
        }
        // The rules know English words only, and not what a "Yes" is for.
        // Nobody waits for this answer.
        let place = format!("app {:?}, window {:?}", target.app, target.window);
        let is_open = matches!(verdict, Verdict::Unsure | Verdict::Ask(Risk::Unclear));
        let doubt = is_open.then(|| -> Asked<'_> {
            let task = check.wishes.join("\nThen: ");
            let description = report.description.clone();
            Box::pin(async move { self.has_doubts(&task, &description, &place).await })
        });

        if !check.follows {
            session.forget_keys();
        }
        reach.deeds = number;
        let spots = Surroundings {
            from: aim
                .from
                .as_ref()
                .and_then(|(_, control)| Some(control.as_ref()?.bounds)),
            windows: screen
                .in_front()
                .into_iter()
                .chain(aim.inside.clone())
                .chain(reach.here.windows.iter().cloned())
                .collect(),
            open: Vec::new(),
        };
        let led = Led {
            report,
            movement,
            spots,
            screen,
            times: check.times,
            session,
            here: &mut reach.here,
            done_at: reach.done_at,
        };
        let after = self.until_done(led, doubt).await;
        reach.done_at = Some(now());
        reach.typed |= matches!(step.action, Action::Fill { .. });
        reach.in_touch = true;
        session.set_elsewhere(false);
        self.desktop.wipe().await;
        after
    }

    /// Waits for a control that the step before brings up, such as an item of
    /// a menu. `None` if the last look at the screen already has it.
    async fn look_for(
        &self,
        action: &Action,
        check: &Check<'_>,
        here: &mut Here,
    ) -> Option<Observation> {
        let place = action
            .place()
            .filter(|place| matches!(place, Place::Named(_)))?;
        let is_there = |screen: &Observation| {
            screen
                .locate(place, Some(check.planned))
                .is_ok_and(|(_, control)| control.is_none_or(|control| control.enabled))
        };
        let start = time::Instant::now();
        let mut fresh = None;
        while !is_there(fresh.as_ref().unwrap_or(check.screen)) && start.elapsed() < TIME_TO_APPEAR
        {
            sleep(LOOK_AGAIN).await;
            self.until_they_are_back(here, check.session).await;
            match self.desktop.observe().await {
                Ok(now) => fresh = Some(now),
                Err(error) => {
                    tracing::info!(error = error.for_log(), "could not look for a control");
                }
            }
        }
        fresh
    }

    /// Shows a step, and returns once the user has done it or something else.
    async fn until_done(&self, led: Led<'_>, mut doubt: Option<Asked<'_>>) -> After {
        let Led {
            mut report,
            movement,
            mut spots,
            screen,
            times,
            session,
            here,
            done_at,
        } = led;
        let mut pauses = session.pauses();
        // Otherwise it is shown once they go on.
        if !session.is_paused() {
            self.show(&report).await;
            self.person.tell(Event::YourTurn);
        }
        let mut shown = now();
        if matches!(movement, Move::OpenApp(_) | Move::FocusWindow(_)) {
            spots.open = self.desktop.open_windows().await;
        }
        let begin = |report: &StepReport, now| {
            Follow::new(
                &movement,
                report.at,
                report.element.as_ref(),
                spots.clone(),
                times,
                now,
            )
        };
        let mut follow = begin(&report, shown);
        // What comes up by itself soon after a step was brought by it.
        let mut keep_up = |follow: &mut Follow, glance: &Glance, has_paused: bool| {
            session.last_used(glance.last_input);
            let is_soon = done_at.is_some_and(|done| now() < done + TIME_TO_OPEN);
            if let Some(front) = glance.front.as_ref().filter(|_| is_soon && !has_paused)
                && here.has(front, session)
            {
                follow.goes_on_in(front);
            }
            follow.keep_up(glance, now());
        };
        keep_up(&mut follow, &self.desktop.glance().await, false);
        if follow.is_away() && !session.with_input(|input| (follow.has_led_away(input), 0)) {
            // What they did there may look like this step.
            session.forget_input();
        }
        // Nobody knows what has happened in the meantime.
        let mut was_paused = false;

        loop {
            match &mut doubt {
                Some(asked) => {
                    if let Ok(has_doubts) = timeout(TICK, asked).await {
                        doubt = None;
                        if has_doubts {
                            report.would_ask = Some(DOUBT);
                            self.show(&report).await;
                        }
                    }
                }
                None => sleep(TICK).await,
            }

            // Also when it was over in a moment, or began before the step was
            // shown.
            if session.is_paused() || session.pauses() != pauses {
                self.desktop.wipe().await;
                session.until_running().await;
                pauses = session.pauses();
                was_paused = true;
                // Whatever they did meanwhile was not for Sky-Dev to know.
                session.forget_input();
                self.show(&report).await;
                self.person.tell(Event::YourTurn);
                shown = now();
            }
            if session.has_instructions() {
                return After::failed(NEW_WISH);
            }
            if session.takes_did_it(shown) {
                return After::worked("The person says that this step is done. Check the effect.");
            }
            let followed = session.with_input(|input| match follow.look(input, now()) {
                Some(Followed::Did(used)) => (Some(true), used),
                Some(Followed::Else) => (Some(false), input.len()),
                None => (None, 0),
            });
            if let Some(is_done) = followed {
                tracing::info!(number = report.number, is_done, "the user did something");
                session.saw_them();
            }
            if followed == Some(true) {
                return After::worked("The person did this step. Check the effect.");
            }

            let glance = self.desktop.glance().await;
            keep_up(&mut follow, &glance, was_paused);
            session.set_elsewhere(follow.is_away());
            // While the bar has the keyboard, nobody knows what is behind it.
            let is_back = was_paused && glance.front.is_some();
            if (is_back || followed == Some(false)) && !follow.is_away() {
                was_paused = false;
                let fresh = match self.look(true).await {
                    Ok(fresh) => fresh,
                    Err(error) => return After::End(Outcome::ScreenFailed(error)),
                };
                if fresh.has_moved_on_from(screen, report.at) {
                    return After::failed(
                        "The person did something, and Sky-Dev cannot tell whether it was this step. Look at what is there now, and go on from there.",
                    );
                }
                let is_lost = follow.is_lost();
                follow.wait_on(now());
                if let Some(control) = report.element.as_ref().filter(|_| is_lost) {
                    // The app has built it anew, and it looks the same. One
                    // that only does not answer would be shown again and
                    // again.
                    let again = fresh
                        .same_as(control)
                        .filter(|again| again.id != control.id)
                        .cloned();
                    report.at = again
                        .as_ref()
                        .map(|control| control.bounds.center())
                        .or(report.at);
                    report.element = again;
                    self.show(&report).await;
                    follow = begin(&report, now());
                }
            }
            if session.alone_for() >= self.settings.patience {
                return After::End(Outcome::NobodyThere(self.settings.patience));
            }
        }
    }

    /// Asks the user for permission. No answer in time means no, and new words
    /// take the question away.
    async fn may(
        &self,
        session: &Session,
        step: String,
        reason: &'static str,
        only_shows: bool,
    ) -> Permission {
        let confirmation = Confirmation {
            step,
            reason,
            time: self.settings.time_to_confirm,
            only_shows,
        };
        tokio::select! {
            biased;
            () = session.until_instructed() => Permission::NewWish,
            is_allowed = self.person.confirm(&confirmation) => {
                if is_allowed {
                    Permission::Yes
                } else {
                    Permission::No
                }
            },
            () = session.until_time_is_up(confirmation.time) => Permission::No,
        }
    }

    async fn show(&self, report: &StepReport) {
        self.desktop.point_out(report).await;
        self.person.tell(Event::Step(report.clone()));
    }

    /// Asks the Decider about a step the rules do not cover. Any problem
    /// means asking the user.
    async fn consult(&self, task: &str, step: &str, purpose: &str, place: &str) -> Verdict {
        match self
            .decide(prompt::is_harmless(task, step, purpose, place))
            .await
        {
            Some(prompt::ALLOW) => Verdict::Allow,
            _ => Verdict::Ask(Risk::Unclear),
        }
    }

    /// Asks the Decider whether a step of a guide needs a word of caution. Any
    /// problem means no: the user decides about every step themselves, and a
    /// warning at each of them would soon be read by nobody.
    async fn has_doubts(&self, task: &str, step: &str, place: &str) -> bool {
        self.decide(prompt::needs_care(task, step, place)).await == Some(prompt::CAREFUL)
    }

    /// `None` if the Decider does not answer.
    async fn decide(&self, question: Question) -> Option<&'static str> {
        // Stopping drops this whole call, so it needs no token of its own.
        let never = sky_providers::CancellationToken::new();
        let decision = self
            .decider
            .decide(&self.settings.decider_model, &question, &never)
            .await
            .inspect_err(|error| tracing::warn!(%error, "the decider did not answer"))
            .ok()?;
        self.person
            .tell(Event::DeciderUsed(decision.usage, decision.timing));
        Some(decision.answer)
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
    // Without any picture, the list says why.
    if news.is_empty() && !now.shots.is_empty() {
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

/// Says exactly what a step does, for the user and the Decider. The app can be
/// left out.
fn describe(action: &Action, aim: &Aim, app: &str) -> String {
    let name = |element: Option<&Element>| match element {
        Some(element) if element.label.is_empty() => format!("a {} without a name", element.role),
        Some(element) => format!("the {} “{}”", element.role, element.label),
        None => "a spot that has no name".to_owned(),
    };
    let what = name(aim.element.as_ref());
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
        Action::Drag { .. } => {
            let dragged = name(aim.from.as_ref().and_then(|(_, dragged)| dragged.as_ref()));
            format!("Drag {dragged} to {what}{place}")
        }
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
        // No text of a model ever belongs into a field for a password.
        Action::Fill { .. } if aim.element.as_ref().is_some_and(|field| field.secure) => {
            format!("Type your own password or code into {what}{place}")
        }
        Action::Fill { text, .. } => {
            let into = match &aim.element {
                Some(_) => format!(" into {what}"),
                None => String::new(),
            };
            match text {
                Some(text) => format!("Type “{text}”{into}{place}"),
                None => format!("Type{into}{place}"),
            }
        }
        Action::PressKeys { keys, written } => {
            // What it may start says more than the key.
            let starts = keys.as_slice() == [Key::Enter] && starts_things(&aim.target());
            match aim.focused.as_ref().and_then(|field| field.value.as_ref()) {
                Some(text) if starts => format!("Press {written} after “{text}”{place}"),
                _ => format!("Press {written}{place}"),
            }
        }
        Action::OpenApp(name) => format!("Open {name}"),
        Action::FocusWindow(title) => format!("Switch to the window “{title}”"),
        Action::Annotate {
            text: Some(text), ..
        } => format!("Note: {text}"),
        Action::Annotate { .. } => format!("Point out {what}{place}"),
        Action::Wait(time) => format!("Wait {:.1} seconds", time.as_secs_f64()),
        Action::AskUser { question, .. } => question.clone(),
        Action::Done(summary) => summary.clone(),
    }
}
