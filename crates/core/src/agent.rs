//! The loop: look, plan, check, act, and look again.

use std::{
    collections::HashSet,
    future::pending,
    mem,
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

use serde::Serialize;
use sky_platform::{
    Element, HIDDEN, Key, MouseButton, OpenWindow, PlatformError, Point, WindowContents, WindowId,
    app_in_words,
};
use sky_providers::{
    Decider, Input, Planner, ProviderError, Question, Reply, Request, Stop, Timing, ToolCall,
    ToolResult, Turn, Usage,
};
use tokio::time::{self, sleep, timeout};

use crate::{
    Asks, Caution, Exchange, Glance, Manner, Observation, Pace, Risk, Session, Shot, Target,
    Verdict,
    action::{Action, ClickKind, Direction, Place, Shape, Step, parse, tools},
    follow::{self, Follow, Followed, Surroundings, may_have_done},
    gate::{
        START_MENUS, asks_for_a_secret, is_a_confirmation, is_any, judge, may_start_things,
        only_leads_somewhere, starts_things, trick_at,
    },
    here::Here,
    prompt, screen,
    session::now,
};

/// Room for the model to think as well as answer.
const REPLY_TOKENS: u32 = 16_000;
const TOO_MANY_AT_ONCE: &str =
    "Not done: that was too much for one reply. Look at what the steps before it did first.";
/// A model that keeps making invalid calls will not get better.
const MOST_MISTAKES: u32 = 5;
/// The same step again and again gets nowhere.
const MOST_REPEATS: u32 = 3;
const MOST_REPEATS_IN_A_PREVIEW: u32 = 10;
/// Replies for each step that a task may have. A model that needs more only
/// costs money.
const MOST_REPLIES: u32 = 2;
/// How often Sky-Dev looks whether a step of a guide was done. No picture is
/// taken for that.
const TICK: Duration = Duration::from_millis(150);
/// How long a control may take to appear that a step before it brings up.
const TIME_TO_APPEAR: Duration = Duration::from_secs(3);
const LOOK_AGAIN: Duration = Duration::from_millis(300);
/// Whoever is in another app for so long has gone there for something else than
/// the step.
const TIME_TO_BE_AWAY: Duration = Duration::from_secs(1);
/// How often Sky-Dev looks whether the user is back from another app.
const LOOK_FOR_THEM: Duration = Duration::from_millis(500);
/// While the system asks for a password, it hides the screen. The user needs a
/// moment to type it.
const TIME_TO_SEE_AGAIN: Duration = Duration::from_secs(30);
const SKIPPED: &str = "Not done: a step before it in the same reply was not done.";
const NEW_WISH: &str = "Not done: the person has just said something new.";
/// Completes "Careful: …" for a step that only a model has doubts about.
pub(crate) const DOUBT: &str = "this may be hard to undo, or may not belong to what you asked for";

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

    /// The same for a place under the agent or its card, which let every click of a task
    /// through.
    async fn what_is_below_ours(&self, at: Point) -> Result<WindowContents, PlatformError> {
        self.what_is_at(at).await
    }

    /// Shows the user where a step happens, or would happen. One that is shown
    /// again takes its own place.
    async fn point_out(&self, report: &StepReport);

    /// What has become of what is pointed out. What is drawn moves along.
    async fn glance(&self) -> Glance {
        Glance::default()
    }

    /// The window that keys would reach now, with nothing in it but the control that has
    /// the keyboard. `None` if nobody can tell.
    async fn focus(&self) -> Option<WindowContents> {
        None
    }

    /// The window that the user worked in before they used one of Sky-Dev's
    /// own. `None` if nobody knows.
    async fn behind_ours(&self) -> Option<OpenWindow> {
        None
    }

    /// Every window that is open, so that a new one can be told from them.
    async fn open_windows(&self) -> Vec<OpenWindow> {
        Vec::new()
    }

    /// Whether a window is still open, only on another desktop than the one that
    /// can be seen.
    async fn is_on_another_desktop(&self, _window: WindowId) -> bool {
        false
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

    /// How long it takes until the user has heard a question, if it is read out to them.
    /// Their time for an answer begins after that.
    fn time_to_hear(&self, _step: &str, _reason: &'static str, _only_shows: bool) -> Duration {
        Duration::ZERO
    }

    /// Whether the task may go on spending money. Asked before each request to
    /// the Planner. Waits as long as the user takes to decide.
    async fn may_spend(&self) -> bool {
        true
    }

    fn tell(&self, event: Event);
}

/// What the user says when something was left to them. They choose one of these,
/// so that nobody types a password here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandedBack {
    Done,
    Yes,
    No,
    /// They have said that it is about no password and no code. Only if it was
    /// `perhaps` one.
    Answer(String),
    /// The same, and they do not want to answer it.
    Skipped,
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

/// The app and the window of a step, as people know them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Whereabouts {
    pub app: String,
    pub window: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Confirmation {
    /// Exactly what would happen, and to what.
    pub step: String,
    /// Where it would happen. Both are empty for a question about no single step.
    pub place: Whereabouts,
    pub reason: &'static str,
    /// What kind of risk that is, if it is about one.
    pub risk: Option<Risk>,
    pub time: Duration,
    /// Nothing happens after a yes. The user is only shown how to do it.
    pub only_shows: bool,
    /// A spoken yes counts, together with something that only the screen shows.
    pub can_be_said: bool,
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
    /// In a guide: they are back where the step is.
    Back,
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
    /// The money for today is spent, and the user does not want to spend more.
    BudgetSpent,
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
    /// What it asks about, if it asks before what is dangerous.
    pub asks: Asks,
    pub pace: Pace,
    /// What the user always wants, in their own words. May be empty.
    pub instructions: String,
    /// In which language it talks, and what was said before.
    pub manner: Manner,
    /// Private mode: the only app that can be seen.
    pub only_app: Option<String>,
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
    /// The user has said that it goes on where they are, whatever app that is.
    /// True for the next look, and for no other.
    says_so: bool,
    here: Here,
    /// An earlier step of the same reply was for typing.
    typed: bool,
    /// The last step was left to the user, because it is about a password or a
    /// code.
    handed_over: bool,
    /// So was the last question, and no step was carried out since.
    was_theirs: bool,
    /// What the user has just answered, with the question. It belongs to what
    /// they want.
    said: Option<String>,
    /// What they have just allowed. Any other step forgets it.
    allowed: Option<Command>,
    /// The last step that they have said yes to.
    approved: Option<Approved>,
}

/// A step that the user has allowed. What only finishes it is not asked about again.
#[derive(Debug)]
struct Approved {
    risk: Risk,
    app: String,
    step: String,
    /// It was carried out.
    is_done: bool,
    /// How many more steps may belong to it.
    left: u8,
}

impl Approved {
    /// Apps ask once or twice whether somebody is sure.
    const FINISHES: u8 = 2;

    /// Whether the yes was for this step as well. `verdict` is what the rules say about it.
    fn covers(&self, verdict: Verdict, action: &Action, target: &Target, step: &str) -> bool {
        if self.app != target.app {
            return false;
        }
        // It did not work the first time. Once it has, the same again is something new.
        if self.step == step {
            return !self.is_done;
        }
        if !self.is_done || self.left == 0 {
            return false;
        }
        match verdict {
            Verdict::Ask(Risk::Unclear | Risk::SomeSetting) | Verdict::Unsure => {
                is_a_confirmation(action, target)
            }
            // "Delete" in the window that asks whether to delete it for good.
            Verdict::Ask(Risk::Delete) => self.risk == Risk::Erase,
            // Another price is another payment, and another file is another file.
            Verdict::Ask(risk) => {
                risk == self.risk && !matches!(risk, Risk::Pay | Risk::Erase | Risk::Shell)
            }
            Verdict::Allow | Verdict::HandOver => false,
        }
    }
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
            // The value of a line comes with single spaces as well.
            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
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
            && (!may_start_things(target) || there.is_some_and(|there| there.trim() == self.text))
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
    says_so: &'a mut bool,
    /// What they did before it was shown may have led them to another app.
    left_by_a_key: bool,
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
    /// Each place that nobody looks at again before the step, and which window was there.
    windows: Vec<(Point, WindowId)>,
    app: String,
    window: String,
    /// The control that has the keyboard.
    focused: Option<Element>,
    /// A list to choose from is open.
    unfolded: bool,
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

impl Spot {
    fn window(&self) -> Option<(Point, WindowId)> {
        self.inside.as_ref().map(|window| (self.at, window.id))
    }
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
            windows: Vec::new(),
            app: target.app.to_owned(),
            window: target.window.to_owned(),
            focused: target.focused.cloned(),
            unfolded: target.unfolded,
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
            windows: spot.window().into_iter().collect(),
            element: spot.element,
            inside: spot.inside,
            ..aim
        }
    }

    /// Whether a step would be in an app that the user keeps to themselves, or in
    /// a password manager, whose name is no secret. Going from there to another
    /// one is possible.
    fn is_out_of_sight(&self, action: &Action) -> bool {
        (self.app == HIDDEN || self.window == HIDDEN)
            && !matches!(action, Action::OpenApp(_) | Action::FocusWindow(_))
    }

    fn target(&self) -> Target<'_> {
        Target {
            app: &self.app,
            window: &self.window,
            element: self.element.as_ref(),
            focused: self.focused.as_ref(),
            unfolded: self.unfolded,
        }
    }

    /// The same for the user.
    fn whereabouts(&self) -> Whereabouts {
        Whereabouts {
            app: app_in_words(&self.app, &self.window).to_owned(),
            window: self.window.clone(),
        }
    }

    /// Where a step is, for the Decider. The user sees it marked.
    fn place(&self) -> String {
        let mut place = format!("app {:?}, window {:?}", self.app, self.window);
        if self.at.is_some() && self.element.is_none() {
            place.push_str(", and nobody can tell what is there");
        }
        place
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
            () = session.until_it_has_run_for(limit) => Outcome::TooMuchTime(limit),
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
            // Whoever pauses it wants to think about its question.
            () = session.until_it_has_run_for(self.settings.most_time) => {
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
            says_so: true,
            here: Here::default(),
            typed: false,
            handed_over: false,
            was_theirs: false,
            said: None,
            allowed: None,
            approved: None,
        }
    }

    async fn work(&self, task: &str, session: &Session) -> Outcome {
        let guides = matches!(self.mode, Mode::Guide);
        // In a guide the user sets the pace.
        let pace = if guides {
            Pace::Normal
        } else {
            self.settings.pace
        };
        let most_at_once = pace.most_at_once();
        let mut request = Request {
            model: self.settings.planner_model.clone(),
            system: prompt::system(&self.mode, &self.settings),
            turns: Vec::new(),
            tools: tools(guides),
            answer_schema: None,
            max_tokens: REPLY_TOKENS,
        };
        let mut reach = self.reach();
        // What the user wants, including later changes.
        let mut wishes = vec![wish(&self.settings.manner.before, task)];
        let before = prompt::before(&self.settings.manner.before);
        let mut news: Vec<_> = before
            .into_iter()
            .chain([prompt::said(task)])
            .map(Input::Text)
            .collect();
        let mut results: Vec<ToolResult> = Vec::new();
        let mut seen: Option<Observation> = None;
        let mut shown = Shown::default();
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
            reach.says_so |= is_new;
            let looked = self.look_on(seen.is_some(), true, &mut reach, session);
            let (mut now, pauses) = match looked.await {
                Ok(Some(looked)) => looked,
                Ok(None) if session.has_instructions() => continue,
                Ok(None) => return Outcome::NobodyThere(self.settings.patience),
                Err(error) => return Outcome::ScreenFailed(error),
            };
            if mem::take(&mut is_new) {
                let when_said = session.take_pointer();
                now.pointer = when_said.or(now.pointer);
                let pointed_at = self.pointed_at(&now, when_said.is_some());
                news.extend(pointed_at.await.map(Input::Text));
            }
            let fresh = shown.missing(&now, &wishes);
            // The same step again is only hopeless if it changed nothing: some
            // pages have to be turned more than once.
            let moved = seen.as_ref().is_some_and(|before| now.differs_from(before));
            if moved && !guides {
                last_step = None;
                last_explanation = None;
            }
            shown.add(&mut request.turns, &mut results, &mut news, fresh);
            let current = seen.insert(now);

            if replies == self.settings.most_steps * MOST_REPLIES {
                return Outcome::TooManySteps(steps);
            }
            replies += 1;
            let may_spend = {
                // Whoever is away for lunch finds the task where they have left it.
                let _held = session.hold_the_clock();
                tokio::select! {
                    biased;
                    () = session.until_instructed() => continue,
                    may_spend = self.person.may_spend() => may_spend,
                }
            };
            if !may_spend {
                return Outcome::BudgetSpent;
            }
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
                if index == most_at_once {
                    skip = Some(TOO_MANY_AT_ONCE);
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
                // In a guide the user has the mouse and the keyboard. A place in
                // a picture is only good for as long as the picture is, and they
                // may have gone on to the next field of a form already.
                let in_picture = step.action.uses_pixels();
                let mut may_be_wrong = guides
                    && (in_picture && session.pauses() != pauses
                        || (in_picture || matches!(step.action, Action::Fill { .. }))
                            && session.has_input());
                // What is at such a place is asked of the app that is there now.
                if guides && in_picture && !may_be_wrong {
                    may_be_wrong = !self.is_here(&mut reach.here, session).await;
                }
                // The steps before may have changed what is there, so this
                // one is judged by a fresh look. A preview changes nothing.
                if unseen && (reach.hands.is_some() || guides) || may_be_wrong {
                    let looked = self.look_on(true, false, &mut reach, session);
                    let fresh = match looked.await {
                        Ok(Some((fresh, _))) => fresh,
                        Ok(None) if session.has_instructions() => {
                            results.push(result(call, NEW_WISH.to_owned(), true));
                            skip = Some(SKIPPED);
                            continue;
                        }
                        Ok(None) => return Outcome::NobodyThere(self.settings.patience),
                        Err(error) => return Outcome::ScreenFailed(error),
                    };
                    let moved = fresh.changed_since(Some(model_saw)).next().is_some();
                    if moved && in_picture {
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

    /// Looks at the screen, and says how often the task had been paused then. A
    /// guide looks only at the app that it is in: while the user is in another
    /// one it waits, and if they leave in the very moment, nobody gets that
    /// picture. `None` if they have something new to say first, or if nobody is
    /// there any more. `anew` if a new plan begins with it.
    async fn look_on(
        &self,
        again: bool,
        anew: bool,
        reach: &mut Reach<'_>,
        session: &Session,
    ) -> Result<Option<(Observation, u64)>, PlatformError> {
        let guides = matches!(self.mode, Mode::Guide);
        loop {
            let says_so = guides
                && (mem::take(&mut reach.says_so)
                    || self.until_they_are_back(&mut reach.here, session).await);
            if guides
                && (session.has_instructions() || session.alone_for() >= self.settings.patience)
            {
                return Ok(None);
            }
            let pauses = session.pauses();
            if guides || anew {
                self.person.tell(Event::Looking);
            }
            if anew {
                // What the user does from now on may already be the next step.
                session.forget_input();
            }
            if says_so {
                session.starts_over(None, now());
            }
            if !guides {
                let seen = self.look(again).await?;
                return Ok(Some((seen, pauses)));
            }
            let (seen, open) = tokio::join!(self.look(again), self.desktop.open_windows());
            let seen = seen?;
            let front = match seen.in_front() {
                Some(front) => Some(front),
                None => self.desktop.behind_ours().await,
            };
            let is_right = says_so
                || self.is_here(&mut reach.here, session).await
                    && front.as_ref().is_none_or(|front| reach.here.knows(front));
            if is_right {
                reach.here.is_in(front, open, pauses);
                return Ok(Some((seen, pauses)));
            }
        }
    }

    /// What the user does in another app is their own business, so a guide does
    /// not look at it. Waits until they are back where it goes on, or have
    /// something to say. Returns whether they said that it goes on where they
    /// are now.
    async fn until_they_are_back(&self, here: &mut Here, session: &Session) -> bool {
        let mut told = None;
        loop {
            session.until_running().await;
            let is_back = self.is_here(here, session).await;
            session.set_elsewhere(!is_back);
            if is_back
                || session.has_instructions()
                || session.alone_for() >= self.settings.patience
            {
                return false;
            }
            let since = *told.get_or_insert_with(|| {
                self.person.tell(Event::Away);
                now()
            });
            if session.takes_did_it(since) {
                session.set_elsewhere(false);
                return true;
            }
            sleep(LOOK_FOR_THEM).await;
        }
    }

    /// Whether the user is where the guide goes on. As long as nobody can tell,
    /// they are not.
    async fn is_here(&self, here: &mut Here, session: &Session) -> bool {
        let glance = self.desktop.glance().await;
        session.last_used(glance.last_input, glance.front.is_some());
        here.sees_a_window(glance.front.is_some());
        // While the card has the keyboard, the window behind it counts.
        let front = match glance.front {
            Some(front) => Some(front),
            None => self.desktop.behind_ours().await,
        };
        match front {
            Some(front) => {
                let is_here = self.goes_on_in(&front, here, session).await;
                here.was_seen(is_here);
                is_here
            }
            None => false,
        }
    }

    /// Whether the guide goes on with this window in front: it is where it was,
    /// or the step before has led there.
    async fn goes_on_in(&self, front: &OpenWindow, here: &mut Here, session: &Session) -> bool {
        if here.knows(front) {
            return true;
        }
        let (brought, came_from) = (here.may_have_brought(front, session), here.came_from(front));
        if !brought && !came_from {
            return false;
        }
        let open = self.desktop.open_windows().await;
        // A dialog of another program is gone once it was answered.
        if brought && !self.is_left_behind(here, &open).await
            || came_from && here.may_be_closed(&open)
        {
            tracing::info!(brought, "the guide goes on in another app");
            here.takes_in(front);
            return true;
        }
        false
    }

    /// Whether the user has gone from the window of the guide to another desktop.
    async fn is_left_behind(&self, here: &Here, open: &[OpenWindow]) -> bool {
        match here.missing(open) {
            Some(window) => self.desktop.is_on_another_desktop(window).await,
            None => false,
        }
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
            // Whoever has paused is busy with something else.
            session.until_running().await;
            let left = self.settings.patience.saturating_sub(session.alone_for());
            if left.is_zero() {
                return;
            }
            sleep(left).await;
        }
    }

    /// Says what the user points at, so that a model knows what they mean by
    /// "this" and "here". `said` means that they were talking.
    async fn pointed_at(&self, screen: &Observation, said: bool) -> Option<String> {
        if screen.one_window {
            return None;
        }
        let at = screen.pointer?;
        let mut there = self.desktop.what_is_at(at).await;
        // Whoever has typed has just used the card, and the pointer is still there. But when
        // it is called, the agent comes up over what they point at.
        if said && there == Err(PlatformError::OwnWindow) {
            there = self.desktop.what_is_below_ours(at).await;
        }
        match there {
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
                let window = check.screen.window.as_ref();
                let fields = window.map_or(&[][..], |window| &window.elements);
                // The password may have been wrong: the page still wants one.
                let still_wants_one = reach.was_theirs && fields.iter().any(|field| field.secure);
                let is_theirs = mem::take(&mut reach.handed_over) || *private || still_wants_one;
                reach.was_theirs = is_theirs;
                let session = check.session;
                let answer = tokio::select! {
                    biased;
                    // Whoever types where the cursor is has answered as well.
                    () = session.until_instructed() => return After::failed(NEW_WISH),
                    () = self.until_nobody_is_there(session) => {
                        return After::End(Outcome::NobodyThere(self.settings.patience));
                    },
                    answer = self.ask(question, is_theirs, fields) => answer,
                };
                return match answer {
                    Ok(answer) => {
                        let after = After::worked(prompt::said(&answer));
                        reach.said = Some(prompt::answered(question, &answer));
                        after
                    }
                    Err(after) => {
                        // "I have done it" means the same as "I did it". They may
                        // have signed in in the browser that opened for that.
                        reach.says_so |= matches!(after, After::Result { failed: false, .. });
                        after
                    }
                };
            }
            Action::Wait(time) => {
                tokio::select! {
                    biased;
                    () = check.session.until_instructed() => return After::failed(NEW_WISH),
                    () = sleep(*time) => {}
                    // Never comes to an end.
                    () = self.keep_track(&mut reach.here, check.session) => {}
                }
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
                reach.was_theirs = false;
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
    /// only hears that they have. `fields` is what the window in front has. The
    /// error is what the model hears otherwise.
    async fn ask(
        &self,
        question: &str,
        is_theirs: bool,
        fields: &[Element],
    ) -> Result<String, After> {
        if !is_theirs && !asks_for_a_secret(question, fields) {
            let answer = self.person.answer(question).await;
            return answer.ok_or_else(|| After::failed("The person did not want to answer."));
        }
        match self.person.hand_over(question, !is_theirs).await {
            HandedBack::Done => Err(After::worked(
                "The person says that they have done it. Check the screen.",
            )),
            HandedBack::Answer(answer) if !is_theirs => Ok(answer),
            HandedBack::Skipped => Err(After::failed("The person did not want to answer.")),
            HandedBack::No | HandedBack::Answer(_) if is_theirs => {
                Err(After::failed("The person did not want to do it."))
            }
            HandedBack::No | HandedBack::Answer(_) => Ok("No.".to_owned()),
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
                // Whoever drags gets two places, also for controls that have a number.
                aim.windows.clear();
                let ends = [Some(from.at), aim.at].into_iter().flatten();
                for at in ends.filter(|_| !screen.one_window) {
                    if let Ok(there) = self.what_lies_at(at).await {
                        aim.windows.push((at, there.window));
                    }
                }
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
        if matches!(place, Place::Pointer) {
            // There, the look was only at what is under the pointer.
            return Ok(Spot {
                inside: screen.in_front(),
                ..listed
            });
        }
        // What covers a window in the background does not matter.
        if screen.one_window || !matches!(place, Place::Pixel { .. }) {
            return Ok(listed);
        }
        // A page or a window is around everything that is in it, and says
        // nothing about this spot.
        let is_around_it = |element: &Element, roles: &[&str]| roles.contains(&element.role);
        let tells = |element: &Element| !is_around_it(element, &["window", "document"]);
        let there = match self.what_lies_at(at).await {
            Ok(there) => there,
            // Nobody has seen what is there, so nobody may click it.
            Err(PlatformError::OwnWindow) if matches!(self.mode, Mode::Control(_)) => {
                return Err(PlatformError::OwnWindow.to_string());
            }
            Err(_) => {
                return Ok(Spot {
                    element: listed.element.filter(tells),
                    ..listed
                });
            }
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

    /// The window that a click at a point would reach. The agent and its card let it through.
    async fn what_lies_at(&self, at: Point) -> Result<WindowContents, PlatformError> {
        let there = self.desktop.what_is_at(at).await;
        if there == Err(PlatformError::OwnWindow) {
            return self.desktop.what_is_below_ours(at).await;
        }
        there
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
        let mut aim = match self.aim(&step.action, screen, None).await {
            Ok(aim) => aim,
            Err(problem) => return Taken::NotDone(Refusal::NoPlace(problem)),
        };
        if aim.is_out_of_sight(&step.action) {
            return Taken::NotDone(Refusal::Failed(PlatformError::HiddenApp));
        }
        let target = aim.target();
        let number = reach.number_of(&step.action);
        let app = app_in_words(target.app, target.window);
        let description = describe(&step.action, &aim, app);
        let mut report = aim.report(number, step, description.clone());

        // One question is enough for a command: typing it, and Enter.
        let allowed = reach.allowed.take();
        let starts_it = allowed.is_some_and(|it| it.is_started_by(&step.action, &target));
        let command = Command::typed(&step.action, &target);
        let caution = session.caution().unwrap_or(self.settings.caution);
        let asks = session.asks().unwrap_or(self.settings.asks);
        let judged = judge(&step.action, &target);
        let is_covered = reach
            .approved
            .as_ref()
            .is_some_and(|it| it.covers(judged, &step.action, &target, &description));
        let leads_on = caution == Caution::Essentials
            && judged == Verdict::Unsure
            && only_leads_somewhere(&step.action, &target);
        let by_rules = match caution.apply(asks, judged) {
            // It takes nobody a second to see that.
            Verdict::Unsure if leads_on => Verdict::Allow,
            Verdict::HandOver => Verdict::HandOver,
            Verdict::Ask(_) | Verdict::Unsure if starts_it && is_a_command(judged) => {
                Verdict::Allow
            }
            Verdict::Ask(_) | Verdict::Unsure if is_covered => Verdict::Allow,
            verdict => verdict,
        };
        let mut is_pointed_out = false;
        let verdict = match by_rules {
            Verdict::Unsure => {
                let task = wishes.join("\nThen: ");
                let place = aim.place();
                let (what, purpose) = (&description, &step.purpose);
                let checked = async {
                    match caution {
                        Caution::Essentials => {
                            let question = prompt::kind_of(&task, what, purpose, &place);
                            self.sort(question, judged).await
                        }
                        Caution::Dangerous => {
                            let question = prompt::is_not_sensitive(&task, what, purpose, &place);
                            self.consult(question).await
                        }
                        Caution::Always | Caution::Never => {
                            let question = prompt::is_harmless(&task, what, purpose, &place);
                            self.consult(question).await
                        }
                    }
                };
                // Whatever the answer is, the place is shown. That takes a moment as well.
                is_pointed_out = reach.hands.is_some();
                if is_pointed_out {
                    tokio::join!(checked, self.desktop.point_out(&report)).0
                } else {
                    checked.await
                }
            }
            verdict => verdict,
        };
        tracing::info!(number, ?verdict, "step checked");
        // The Decider may have taken a few seconds.
        if session.has_instructions() {
            if is_pointed_out {
                self.desktop.wipe().await;
            }
            return Taken::NotDone(Refusal::NewWish);
        }

        let (Some(hands), Some(movement)) = (reach.hands, aim.movement.take()) else {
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
                // They see which place it is about while they decide.
                if !is_pointed_out {
                    self.desktop.point_out(&report).await;
                }
                let refusal = match self
                    .may(
                        session,
                        description,
                        aim.whereabouts(),
                        risk.reason(),
                        false,
                    )
                    .await
                {
                    // It is allowed for the place that the question has named.
                    Permission::Yes if !self.still_reaches(screen, &aim, &movement).await => {
                        Some(Refusal::TakenOver)
                    }
                    Permission::Yes => None,
                    Permission::No => Some(Refusal::NotAllowed),
                    Permission::NewWish => Some(Refusal::NewWish),
                };
                if let Some(refusal) = refusal {
                    self.desktop.wipe().await;
                    return Taken::NotDone(refusal);
                }
                reach.approved = Some(Approved {
                    risk,
                    app: aim.app.clone(),
                    step: report.description.clone(),
                    is_done: false,
                    left: Approved::FINISHES,
                });
                // The person read exactly what would happen and said yes,
                // after whatever they did before. Reaching for the mouse to
                // answer is not taking over.
                looked = session.pauses();
            }
            // `consult` never returns this. Doing nothing is the safe reading.
            Verdict::Unsure => return Taken::NotDone(Refusal::Unclear),
        }

        reach.deeds = number;
        if is_pointed_out {
            self.person.tell(Event::Step(report.clone()));
        } else {
            self.show(&report).await;
        }
        // Showing takes time, and so does asking a model.
        if session.pauses() != looked {
            return Taken::NotDone(Refusal::TakenOver);
        }
        if session.has_instructions() {
            return Taken::NotDone(Refusal::NewWish);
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
                    "Let Sky-Dev use your mouse and keyboard for the rest of this task".to_owned(),
                    Whereabouts::default(),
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
                reach.allowed = command.filter(|_| is_a_command(judged) && !starts_it);
                reach.approved = reach.approved.take().and_then(|it| {
                    if it.step == report.description {
                        Some(Approved {
                            is_done: true,
                            ..it
                        })
                    } else if is_covered && it.left > 1 {
                        Some(Approved {
                            left: it.left - 1,
                            ..it
                        })
                    } else {
                        // Something else was done since.
                        None
                    }
                });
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
        let fresh = self.look_for(&step.action, &check, reach).await;
        let screen = fresh.as_ref().unwrap_or(check.screen);
        let aim = match self.aim(&step.action, screen, Some(check.planned)).await {
            Ok(aim) => aim,
            Err(problem) => return After::failed(Refusal::NoPlace(problem).for_model()),
        };
        if aim.is_out_of_sight(&step.action) {
            return After::failed(PlatformError::HiddenApp.to_string());
        }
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
                // Half a letter is nothing to go on with.
                if matches!(movement, Move::TypeText(_)) && now.focused {
                    session.until_they_have_typed(follow::THINKING).await;
                }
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
            verdict if starts_it && is_a_command(verdict) => Verdict::Allow,
            verdict => verdict,
        };
        tracing::info!(number, ?verdict, "step checked");
        report.for_the_user = verdict == Verdict::HandOver;
        if let Verdict::Ask(risk) = verdict {
            if risk.is_a_common_trick() {
                match self
                    .may(
                        session,
                        report.description.clone(),
                        aim.whereabouts(),
                        risk.reason(),
                        true,
                    )
                    .await
                {
                    Permission::Yes => {
                        reach.allowed =
                            Command::typed(&step.action, &target).filter(|_| is_a_command(verdict));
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
        let place = aim.place();
        let is_open = matches!(verdict, Verdict::Unsure | Verdict::Ask(Risk::Unclear));
        let doubt = is_open.then(|| -> Asked<'_> {
            let task = check.wishes.join("\nThen: ");
            let description = report.description.clone();
            Box::pin(async move { self.has_doubts(&task, &description, &place).await })
        });

        // Asked before the keys are forgotten.
        let left_by_a_key = session.with_input(|input| (follow::may_have_left_by_a_key(input), 0));
        if !check.follows {
            session.forget_keys();
        }
        reach.deeds = number;
        reach.here.begins_step(match &movement {
            Move::OpenApp(_) | Move::FocusWindow(_) => true,
            Move::PressKeys(keys) => follow::switches_apps(keys),
            Move::Click { .. } => aim.inside.as_ref().is_some_and(follow::has_other_apps),
            _ => false,
        });
        let spots = Surroundings {
            from: aim
                .from
                .as_ref()
                .and_then(|(_, control)| Some(control.as_ref()?.bounds)),
            windows: screen
                .in_front()
                .into_iter()
                .chain(aim.inside.clone())
                .chain(reach.here.windows().iter().cloned())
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
            says_so: &mut reach.says_so,
            left_by_a_key,
        };
        let after = self.until_done(led, doubt).await;
        reach.typed |= matches!(step.action, Action::Fill { .. });
        // Something was done since a question about a password, so that the next
        // one is a new one.
        reach.was_theirs &= matches!(after, After::Result { failed: true, .. });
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
        reach: &mut Reach<'_>,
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
            // Then it goes on where they are now, and this step is for where they
            // were.
            let goes_on_here = self
                .until_they_are_back(&mut reach.here, check.session)
                .await;
            reach.says_so |= goes_on_here;
            // It may have ended because nobody comes back.
            if goes_on_here
                || check.session.has_instructions()
                || check.session.alone_for() >= self.settings.patience
            {
                break;
            }
            match self.desktop.observe().await {
                // Unless they have left in this very moment.
                Ok(now) if now.in_front().is_none_or(|front| reach.here.knows(&front)) => {
                    fresh = Some(now);
                }
                Ok(_) => {}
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
            says_so,
            left_by_a_key,
        } = led;
        let mut pauses = session.pauses();
        // Otherwise it is shown once they go on.
        if !session.is_paused() {
            self.show(&report).await;
            self.person.tell(Event::YourTurn);
        }
        let mut shown = now();
        if matches!(movement, Move::OpenApp(_) | Move::FocusWindow(_)) {
            let open = self.desktop.open_windows().await;
            spots.open = open.iter().map(|window| window.id).collect();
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
        let mut front = self.keep_up(&mut follow, here, session).await;
        if follow.is_away() {
            let done_at = session.with_input(|input| {
                let done = !left_by_a_key && follow.has_led_away(input);
                (input.last().filter(|_| done).map(|event| event.at), 0)
            });
            let has_led_away = match done_at {
                Some(at) => {
                    !here.was_away_at(at) && !self.has_gone_by_themselves(None, here, session).await
                }
                None => false,
            };
            if !has_led_away {
                // What they did there may look like this step.
                session.with_input(|input| ((), input.len()));
            }
        }
        // Nobody knows what has happened in the meantime.
        let mut was_paused = false;
        // Since when they have been in another app, and whether they were told.
        let mut away: Option<(Instant, bool)> = None;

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
                // They may still be in the other app, and are told so once more.
                away = None;
            }
            if session.has_instructions() {
                return After::failed(NEW_WISH);
            }
            if session.takes_did_it(shown) {
                *says_so = true;
                here.step_is_over(None);
                return if follow.is_away() {
                    // What else was planned is for the app that they have left.
                    After::failed(
                        "The person says to go on in the app that is in front now. Look whether this step was done.",
                    )
                } else {
                    After::worked("The person says that this step is done. Check the effect.")
                };
            }
            let mut until = now();
            let mut clicked = None;
            let followed = session.with_input(|input| match follow.look(input, now()) {
                Some(Followed::Did(used)) => {
                    let last = used.checked_sub(1).and_then(|last| input.get(last));
                    until = last.map_or(until, |event| event.at);
                    clicked = last.and_then(|last| follow.around_the_click(last));
                    (Some(true), used)
                }
                Some(Followed::Else) => (Some(false), input.len()),
                None => (None, 0),
            });
            if let Some(is_done) = followed {
                tracing::info!(number = report.number, is_done, "the user did something");
                session.saw_them();
            }
            if followed == Some(true) {
                let has_gone = follow.is_away()
                    && self
                        .has_gone_by_themselves(Some(until), here, session)
                        .await;
                here.step_is_over(front.as_ref().filter(|_| !has_gone));
                session.starts_over(clicked, until);
                if has_gone {
                    session.has_gone_elsewhere();
                }
                return After::worked("The person did this step. Check the effect.");
            }

            front = self.keep_up(&mut follow, here, session).await;
            // While the card has the keyboard, nobody knows what is behind it.
            let is_back = was_paused && front.is_some();
            let is_quiet = is_back || followed == Some(false);
            if let Some(front) = front.as_ref().filter(|_| is_quiet)
                && !here.knows(front)
                && !is_any(&front.app, START_MENUS)
            {
                follow.was_led_astray(front, now());
            }
            session.set_elsewhere(follow.is_away());
            // On the way to an app, they are at the taskbar for a moment. And the
            // step may have led there, and is over once it has settled.
            let is_elsewhere =
                follow.is_away() && !session.with_input(|input| (follow.is_settling(input), 0));
            away = match away {
                _ if session.is_paused() => None,
                Some((_, true)) if !follow.is_away() => {
                    self.person.tell(Event::Back);
                    None
                }
                Some((since, false)) if is_elsewhere && now() >= since + TIME_TO_BE_AWAY => {
                    self.person.tell(Event::Away);
                    Some((since, true))
                }
                known => is_elsewhere.then(|| known.unwrap_or((now(), false))),
            };
            if is_quiet && !follow.is_away() {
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
                } else if report.element.is_none() && report.at.is_some() {
                    // Whoever turns the wheel makes it go away. But the page is
                    // where it was.
                    self.show(&report).await;
                }
            }
            if session.alone_for() >= self.settings.patience {
                return After::End(Outcome::NobodyThere(self.settings.patience));
            }
        }
    }

    /// Whether the user has gone to the app that is in front, and no step has led
    /// there, although no event tells of it. `after` if only what they did after
    /// that moment says so.
    async fn has_gone_by_themselves(
        &self,
        after: Option<Instant>,
        here: &Here,
        session: &Session,
    ) -> bool {
        session.did_something_unseen(after)
            || self
                .is_left_behind(here, &self.desktop.open_windows().await)
                .await
    }

    /// Sees what has become of the control and the windows, and returns the one
    /// that is in front.
    async fn keep_up(
        &self,
        follow: &mut Follow,
        here: &mut Here,
        session: &Session,
    ) -> Option<OpenWindow> {
        let glance = self.desktop.glance().await;
        session.last_used(glance.last_input, glance.front.is_some());
        here.sees_a_window(glance.front.is_some());
        if let Some(front) = &glance.front
            && self.goes_on_in(front, here, session).await
        {
            follow.goes_on_in(front);
        }
        follow.keep_up(&glance, now());
        glance.front
    }

    /// Asks the user for permission. No answer in time means no, and new words
    /// take the question away.
    async fn may(
        &self,
        session: &Session,
        step: String,
        place: Whereabouts,
        reason: &'static str,
        only_shows: bool,
    ) -> Permission {
        let risk = Risk::of(reason);
        let time = self.settings.time_to_confirm;
        let confirmation = Confirmation {
            time: time + self.person.time_to_hear(&step, reason, only_shows),
            step,
            place,
            reason,
            risk,
            only_shows,
            can_be_said: !only_shows && risk.is_some_and(Risk::can_be_allowed_aloud),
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
            () = session.until_it_has_run_for(confirmation.time) => Permission::No,
        }
    }

    /// Whether a step would still reach what it was judged by. A question can be open for a
    /// long time, and the person may have gone to another window meanwhile, or to another
    /// message in the same one.
    async fn still_reaches(&self, screen: &Observation, aim: &Aim, movement: &Move) -> bool {
        // There it does not matter what is in front.
        if screen.one_window {
            return true;
        }
        let mut still = true;
        if matches!(movement, Move::TypeText(_) | Move::PressKeys(_)) {
            let now = self.desktop.focus().await;
            still = (screen.window.as_ref().zip(now.as_ref()))
                .is_none_or(|(then, now)| has_the_same_focus(then, now));
        }
        // A click on a control that has a number is not in here: it finds out by itself what
        // lies over that.
        for (at, window) in &aim.windows {
            // If nobody can tell, the yes counts.
            let there = self.what_lies_at(*at).await.ok();
            still &= there.is_none_or(|there| there.window == *window);
        }
        if !still {
            tracing::info!("what was allowed is no longer in front");
        }
        still
    }

    async fn show(&self, report: &StepReport) {
        self.desktop.point_out(report).await;
        self.person.tell(Event::Step(report.clone()));
    }

    /// Asks the Decider about a step the rules do not cover. Any problem
    /// means asking the user.
    async fn consult(&self, question: Question) -> Verdict {
        match self.decide(question).await {
            Some(prompt::ALLOW) => Verdict::Allow,
            Some(_) => Verdict::Ask(Risk::Unclear),
            None => Verdict::Ask(Risk::Unchecked),
        }
    }

    /// Asks the Decider which kind of step this is. It can add a question, and never take one
    /// away that the rules want. `judged` is what the rules say. Without an answer the task
    /// goes on, but not with something that they have found and only the user could want.
    async fn sort(&self, question: Question, judged: Verdict) -> Verdict {
        let risk = match self.decide(question).await {
            Some(prompt::PAY) => Risk::Pay,
            Some(prompt::CREDENTIALS) => Risk::Credentials,
            Some(prompt::POWER_OFF) => Risk::PowerOff,
            Some(prompt::PROTECTION) => Risk::Protection,
            Some(prompt::PERMANENT_DELETE) => Risk::Erase,
            Some(prompt::NOT_ASKED) => Risk::NotAsked,
            Some(_) => return Verdict::Allow,
            None => match judged {
                Verdict::Ask(risk @ (Risk::Send | Risk::Shell | Risk::Delete)) => risk,
                _ => return Verdict::Allow,
            },
        };
        Verdict::Ask(risk)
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

/// Whether the rules have found a command, whatever it does.
const fn is_a_command(verdict: Verdict) -> bool {
    matches!(
        verdict,
        Verdict::Ask(Risk::Shell | Risk::PowerOff | Risk::Erase | Risk::Protection)
    )
}

/// Whether keys would still reach what was asked about.
fn has_the_same_focus(then: &WindowContents, now: &WindowContents) -> bool {
    // A list says that it has the keyboard, and so does the entry in it.
    let had_it: Vec<&Element> = then.elements.iter().filter(|it| it.focused).collect();
    let has_it = now.elements.iter().find(|it| it.focused);
    let is_same_title = have_the_same_name(&then.title, &now.title);
    let is_same = match has_it {
        Some(now) if !had_it.is_empty() => {
            let mut before = had_it.into_iter();
            before.any(|then| is_the_same_field(then, now, is_same_title))
        }
        _ => is_same_title,
    };
    then.window == now.window && is_same
}

/// Whether what has the keyboard is still what was asked about. Pages build a field anew,
/// so its name counts as well. Somebody may have added a word to what is in it, but
/// another message is something else. An empty line looks the same in every chat. So there
/// only the line itself counts, as long as it and its window have the same name.
fn is_the_same_field(then: &Element, now: &Element, is_same_title: bool) -> bool {
    let is_itself = then.id == now.id;
    let has_its_name = then.role == now.role && have_the_same_name(&then.label, &now.label);
    let is_a_line = ["text field", "document", "combo box"].contains(&now.role);
    let text = |field: &Element| field.value.clone().unwrap_or_default();
    let (then, now) = (text(then), text(now));
    // Where Sky-Dev has cut it.
    let (then, now) = (then.trim_end_matches('…'), now.trim_end_matches('…'));
    if then.is_empty() || now.is_empty() {
        return is_same_title && has_its_name && (is_itself || !is_a_line);
    }
    (is_itself || has_its_name) && (then.starts_with(now) || now.starts_with(then))
}

/// Whether two names are of the same thing. One of them may have more words: how many messages
/// are new, or that something was changed.
fn have_the_same_name(then: &str, now: &str) -> bool {
    let words = |name: &str| -> HashSet<String> {
        name.split(|letter: char| !letter.is_alphabetic())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let (then, now) = (words(then), words(now));
    then.is_subset(&now) || now.is_subset(&then)
}

/// What the user wants, for whoever does not know what was said before. "Yes, please" says
/// nothing by itself.
fn wish(before: &[Exchange], task: &str) -> String {
    let asked = before
        .last()
        .filter(|last| last.answered.trim_end().ends_with('?'));
    asked.map_or_else(
        || task.to_owned(),
        |last| {
            let answer = prompt::answered(last.answered.trim(), task);
            format!("{}\n{answer}", last.said)
        },
    )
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

/// Where something stands in the conversation.
#[derive(Debug, Clone, Copy)]
struct Standing {
    turn: usize,
    item: usize,
}

/// What the model has been shown last: one picture of each display, and one list. Older
/// ones are out of date, and every request would pay for them again.
#[derive(Default)]
struct Shown {
    pictures: Vec<(Shot, Standing)>,
    list: Option<(String, Standing)>,
}

/// What a model does not know yet about the screen.
struct Fresh {
    pictures: Vec<Shot>,
    list: Option<String>,
    /// Instead of a picture.
    note: Option<&'static str>,
}

impl Shown {
    const OLD_PICTURE: &str = "(An older picture, left out.)";
    const OLD_LIST: &str = "(An older list of the controls, left out.)";

    fn missing(&self, now: &Observation, wishes: &[String]) -> Fresh {
        let list = now.list_for(wishes);
        let is_told = self.list.as_ref().is_none_or(|(last, _)| *last != list);
        let last = |number| {
            let mut pictures = self.pictures.iter().map(|(shot, _)| shot);
            pictures.find(|shot| shot.number == number)
        };
        let is_needed = |shot: &&Shot| {
            last(shot.number).is_none_or(|last| shot.is_worth_showing(last, is_told))
        };
        let pictures: Vec<Shot> = now.shots.iter().filter(is_needed).cloned().collect();
        // Without any picture, the list says why.
        let is_quiet = pictures.is_empty() && !now.shots.is_empty();
        Fresh {
            note: is_quiet.then_some(if is_told {
                "The displays look the same as before, or nearly so. The last picture is still right."
            } else {
                "The displays look the same as before."
            }),
            pictures,
            list: is_told.then_some(list),
        }
    }

    /// Adds what is new to the conversation, and takes out what it replaces.
    fn add(
        &mut self,
        turns: &mut Vec<Turn>,
        results: &mut Vec<ToolResult>,
        news: &mut Vec<Input>,
        fresh: Fresh,
    ) {
        let mut pictures = Vec::new();
        for shot in fresh.pictures {
            news.push(Input::Text(format!(
                "Display {} now, {} by {} pixels:",
                shot.number, shot.map.width, shot.map.height
            )));
            news.push(Input::Jpeg(shot.jpeg.clone()));
            pictures.push((shot, news.len() - 1));
        }
        news.extend(fresh.note.map(|note| Input::Text(note.to_owned())));
        let list = fresh.list.map(|list| {
            news.push(Input::Text(list.clone()));
            (list, news.len() - 1)
        });
        let first = add_turn(turns, results, news);
        let standing = |item| Standing {
            item: first.item + item,
            ..first
        };
        // Some models only go on with a conversation that nobody has touched.
        let may_change = !turns
            .iter()
            .any(|turn| matches!(turn, Turn::Model(reply) if reply.needs_its_history()));
        let mut leave_out = |old: Standing, instead: &str| {
            if may_change && let Some(input) = input_at(turns, old) {
                *input = Input::Text(instead.to_owned());
            }
        };
        for (shot, item) in pictures {
            let is_same = |(old, _): &(Shot, Standing)| old.number == shot.number;
            if let Some(index) = self.pictures.iter().position(is_same) {
                leave_out(self.pictures.swap_remove(index).1, Self::OLD_PICTURE);
            }
            self.pictures.push((shot, standing(item)));
        }
        if let Some((list, item)) = list
            && let Some((_, old)) = self.list.replace((list, standing(item)))
        {
            leave_out(old, Self::OLD_LIST);
        }
    }
}

fn input_at(turns: &mut [Turn], at: Standing) -> Option<&mut Input> {
    match turns.get_mut(at.turn)? {
        Turn::User(content) => content.get_mut(at.item),
        Turn::ToolResults(results) => results.first_mut()?.content.get_mut(at.item),
        Turn::Model(_) => None,
    }
}

/// Models expect the result of a call right after it. Everything new goes with
/// it, or in a message from the user if there was no call. Returns where the first of the
/// news stands.
fn add_turn(
    turns: &mut Vec<Turn>,
    results: &mut Vec<ToolResult>,
    news: &mut Vec<Input>,
) -> Standing {
    let news = std::mem::take(news);
    let item = if let Some(first) = results.first_mut() {
        let item = first.content.len();
        first.content.extend(news);
        turns.push(Turn::ToolResults(std::mem::take(results)));
        item
    } else if let Some(Turn::User(content)) = turns.last_mut() {
        // After an interrupted plan there may be two messages in a row.
        let item = content.len();
        content.extend(news);
        item
    } else {
        turns.push(Turn::User(news));
        0
    };
    Standing {
        turn: turns.len() - 1,
        item,
    }
}

fn result(call: &ToolCall, text: String, failed: bool) -> ToolResult {
    ToolResult {
        call_id: call.id.clone(),
        content: vec![Input::Text(text)],
        failed,
    }
}

/// What people call a kind of control. Systems have words of their own.
fn kind_of(element: &Element) -> &str {
    match element.role {
        "combo box" => "drop-down list",
        "spinner" => "number field",
        "group" => "area",
        "list item" | "tree item" => "entry",
        role => role,
    }
}

/// Says exactly what a step does, for the user and the Decider. The app can be
/// left out.
fn describe(action: &Action, aim: &Aim, app: &str) -> String {
    let name = |element: Option<&Element>| {
        let Some(element) = element else {
            return "the marked place".to_owned();
        };
        let kind = kind_of(element);
        if !element.label.is_empty() {
            return format!("the {kind} “{}”", element.label);
        }
        let article = if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        };
        format!("{article} {kind} without a name")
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
        Action::TypeText(text) => {
            let into = match &aim.focused {
                Some(field) => format!(" into {}", name(Some(field))),
                None => String::new(),
            };
            format!("Type “{text}”{into}{place}")
        }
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
            // What these do depends on what has the keyboard, and on what is in
            // it: a message, or a command.
            let enters = keys.contains(&Key::Enter);
            let presses = enters || keys.as_slice() == [Key::Space];
            let Some(there) = aim.focused.as_ref().filter(|_| presses) else {
                return format!("Press {written}{place}");
            };
            let control = name(Some(there));
            match &there.value {
                Some(text) if enters && starts_things(&aim.target()) => {
                    format!("Press {written} to start “{text}”{place}")
                }
                Some(text) => format!("Press {written} after “{text}” in {control}{place}"),
                None => format!("Press {written} on {control}{place}"),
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
