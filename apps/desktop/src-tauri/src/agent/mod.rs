//! Runs tasks: connects the agent in `sky-core` to this computer, the chosen
//! models and the panel.

mod aside;
pub mod commands;
mod desktop;
mod drawing;
pub mod marks;
mod person;
mod takeover;
pub mod talk;
pub mod view;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use sky_core::{
    Access, Action, Agent, Asks, BackgroundHands, Caution, ControlHands, HandedOver, Hands, Manner,
    Mode, Outcome, Pace, Reaction, Refusal, Session, Settings, Step, Taken, TakeoverWatch,
    may_teach_a_way,
};
use sky_platform::{PlatformError, Point, UserEvent, UserInput, Watching};
use sky_providers::{CancellationToken, Client, ProviderId};
use tauri::{AppHandle, Manager};
use tokio::time::sleep;

use crate::{
    doctor::Turn,
    history, memory,
    models::{Choice, Models, ModelsError, Role, blocking},
    platform::System,
    preferences::{Choices, ModeName, Preferences},
    settings_window, update, voice,
};
use aside::KeepsAside;
use desktop::{By, ScreenDesktop, SpokenDesktop};
use person::{Answer, PanelPerson};
use takeover::Takeover;
use view::{Theirs, View, Words};

pub use desktop::give_keyboard_back;

/// In a guide, the user sets the pace.
const MOST_STEPS_OF_A_GUIDE: u32 = 40;
const MOST_TIME_TO_GUIDE: Duration = Duration::from_secs(60 * 60);
/// How long a guide waits for someone who has gone away.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
const TIME_TO_CONFIRM: Duration = Duration::from_secs(30);
/// One step that was said, with the question it may come with, which is read out.
const MOST_TIME_FOR_A_STEP: Duration = Duration::from_secs(90);
/// A preview goes on by itself once the user has been still for this long.
/// It changes nothing, so there is nothing to be careful about.
const STILL: Duration = Duration::from_secs(2);
/// A step that was said is over in a moment. What comes right after it waits
/// this long for that, and is not turned away.
const TIME_FOR_A_STEP_TO_END: Duration = Duration::from_secs(2);
/// "Again" means the command before it only for this long.
const TIME_TO_REPEAT: Duration = Duration::from_secs(20);
const LOOK_AGAIN: Duration = Duration::from_millis(20);
/// Whatever has begun hears Esc by itself after this moment.
pub const TO_HEAR_BY_ITSELF: Duration = Duration::from_secs(1);
/// What begins this soon after a task belongs to what the user has asked for.
const STILL_TALKING: Duration = Duration::from_secs(2);
/// How the user sees a task in the list of usage.
const LONGEST_NAME: usize = 60;
const TOO_LATE: &str = "That task has already ended. Say or type it once more to start a new one.";
const DOCTOR_IS_TESTING: &str = "Doctor is testing Sky-Dev right now. Try again when it is done.";
const NO_ESC: &str = "Sky-Dev cannot hear the Esc key, so it did not start in Control mode. Open Settings, then Doctor, and check the permissions.";
/// The button "I need help" says this for the user. The model answers in the
/// language it was asked in, and this is not it.
const HELP: &str = "(I pressed the button \"I need help\".) I cannot find this or do not know how to do it. Explain it in another way, in the language I used before, and show me the step again.";

/// The user has typed something into one of our windows, and it is not sent yet.
static IS_WRITING: AtomicBool = AtomicBool::new(false);

/// What was typed has been sent, or is out of sight.
pub fn nothing_is_written() {
    IS_WRITING.store(false, Ordering::Relaxed);
}

fn is_writing() -> bool {
    IS_WRITING.load(Ordering::Relaxed)
}

/// The task that is running, and what the agent and its card show.
#[derive(Default)]
pub struct Current {
    task: Mutex<Option<Task>>,
    view: Mutex<View>,
    /// The last step that the user said, and when.
    last: Mutex<Option<(Step, Instant)>>,
}

#[derive(Clone)]
struct Task {
    session: Arc<Session>,
    person: Arc<PanelPerson>,
    takeover: Arc<Mutex<Takeover>>,
    mode: ModeName,
    background: Arc<BackgroundHands>,
    access: Arc<Access>,
    /// One step that the user said, without a plan. The card keeps showing
    /// what was there before.
    single: bool,
    began: Instant,
    /// What the user does from now on is only about what is left on the
    /// screen.
    over: Arc<AtomicBool>,
}

impl Current {
    fn task(&self) -> Option<Task> {
        self.task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Fails if another task is running.
    fn begin(&self, task: &Task) -> Result<(), ModelsError> {
        let mut current = self.task.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(running) = current.as_ref() {
            return Err(ModelsError::Told(running.is_busy().to_owned()));
        }
        *current = Some(task.clone());
        Ok(())
    }

    fn end(&self) {
        *self.task.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Task {
    fn new(app: &AppHandle, person: PanelPerson, mode: ModeName, single: bool) -> Self {
        let session = Arc::<Session>::default();
        let access = Arc::new(Access::new(System::platform(app), Arc::clone(&session)));
        Self {
            session,
            person: Arc::new(person),
            takeover: Arc::default(),
            mode,
            background: Arc::new(BackgroundHands::new(Arc::clone(&access))),
            access,
            single,
            began: Instant::now(),
            over: Arc::default(),
        }
    }

    fn takeover(&self) -> std::sync::MutexGuard<'_, Takeover> {
        self.takeover.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Why nothing else can begin while this goes on.
    const fn is_busy(&self) -> &'static str {
        if self.single {
            "Sky-Dev is still doing what you said a moment ago. Wait for it, or answer its question."
        } else {
            "Sky-Dev is still working. Stop that task first."
        }
    }

    fn pause(&self, app: &AppHandle) {
        tracing::info!("paused by the user");
        self.used_panel();
        self.takeover().decides(true);
        self.session.pause();
        voice::hush(app);
        view::update(app, |view| view.pause(false));
        marks::draw_soon(app);
    }

    fn resume(&self, app: &AppHandle) {
        tracing::info!("resumed");
        self.used_panel();
        self.takeover().decides(false);
        self.session.resume();
        view::update(app, view::View::resume);
        marks::draw_soon(app);
    }

    /// Whether the mouse and keyboard are the user's own during this task.
    fn leaves_input_to_user(&self) -> bool {
        match self.mode {
            ModeName::Guide => true,
            ModeName::Background => self.background.in_background(),
            ModeName::Preview | ModeName::Control => false,
        }
    }

    /// The user is dealing with us, so that is not taking over.
    fn used_panel(&self) {
        self.takeover().watch.used_our_window(Instant::now());
    }
}

/// Stops the running task, if there is one, and whatever Sky-Dev is saying or thinking
/// about.
pub fn stop(app: &AppHandle) {
    voice::hush(app);
    voice::stop_thinking(app);
    let Some(task) = app.state::<Current>().task() else {
        // What is left of the last one goes as well.
        marks::clear(app);
        return;
    };
    task.takeover().stop_pressed.get_or_insert(Instant::now());
    task.session.stop();
}

/// Pauses the running task until the user says to go on.
pub fn pause(app: &AppHandle) {
    if let Some(task) = app.state::<Current>().task() {
        task.pause(app);
    }
}

pub fn resume(app: &AppHandle) {
    if let Some(task) = app.state::<Current>().task() {
        task.resume(app);
    }
}

/// A click on the agent while the task is paused. It goes on then, unless it was only
/// paused because the user has moved the mouse there to hold it.
pub fn go_on(app: &AppHandle) {
    let Some(task) = app.state::<Current>().task() else {
        return;
    };
    let holds = task.takeover().came_to_hold_it(Instant::now());
    if holds {
        task.pause(app);
    } else {
        task.resume(app);
    }
}

/// How often the user wants to be asked, from the next step on.
pub fn set_caution(app: &AppHandle, caution: Caution) {
    if let Some(task) = app.state::<Current>().task() {
        task.session.set_caution(caution);
    }
}

/// The same for what it asks about.
pub fn set_asks(app: &AppHandle, asks: Asks) {
    if let Some(task) = app.state::<Current>().task() {
        task.session.set_asks(asks);
    }
}

/// Something the user has typed or said.
pub struct Told {
    pub text: String,
    /// They are answered the way that they have asked.
    pub spoken: bool,
    /// Where the pointer was then, if the system told. It is what they mean by
    /// "this" and "here".
    pub pointer: Option<Point>,
}

impl Told {
    pub const fn typed(text: String) -> Self {
        Self {
            text,
            spoken: false,
            pointer: None,
        }
    }

    pub const fn spoken(text: String, pointer: Option<Point>) -> Self {
        Self {
            text,
            spoken: true,
            pointer,
        }
    }
}

/// Answers the question that is open, or changes the running task. It goes on
/// at once.
pub fn tell(app: &AppHandle, told: &Told) -> Result<(), ModelsError> {
    let text = commands::checked(&told.text)?;
    let task = app
        .state::<Current>()
        .task()
        .filter(|task| !task.over.load(Ordering::Relaxed))
        .ok_or_else(|| ModelsError::Told(TOO_LATE.to_owned()))?;
    // A single step has no plan that could change.
    if task.single {
        return Err(ModelsError::Told(task.is_busy().to_owned()));
    }
    let words = view::read(app, |view| view.takes_words_as(&text));
    if let Words::Refused(reason) = words {
        // "Continue" ends a pause, also while Sky-Dev waits for a button.
        if how_to_answer(app).is_some() {
            task.resume(app);
        }
        return Err(ModelsError::Told(reason.to_owned()));
    }
    task.person.set_spoken(told.spoken);
    // Whatever was being read out is about how it was before.
    voice::hush(app);
    if let Words::No(question) = words {
        commands::press(app, question, commands::Button::No);
        return Ok(());
    }
    if let Words::Answer(question) = words {
        view::update(app, |view| view.add_answer(&text));
        task.resume(app);
        task.person.receive(question, Answer::Words(text));
        return Ok(());
    }
    view::update(app, |view| view.change(&text));
    task.session.pointed_at(told.pointer);
    task.session.instruct(text);
    task.resume(app);
    Ok(())
}

/// Takes something that was said for the answer to a question that only a button answers
/// otherwise. A yes counts only together with the number on the screen, and a no always
/// does. `is_done` says that they have done something themselves, and `called` that they
/// have said its name. Returns whether it was an answer.
pub fn answer_aloud(app: &AppHandle, text: &str, is_done: bool, called: bool) -> bool {
    let question = view::read(app, |view| view.question().cloned());
    let Some(question) = question.filter(|question| !question.is_for_words()) else {
        return false;
    };
    let number = question
        .permission
        .as_ref()
        .and_then(|permission| permission.number.as_deref());
    // Whoever has called it can also say what to do instead, if that changes the task. With
    // anything else, a no is all that there is to say.
    let can_change =
        called && question.permission.is_some() && situation(app) != Situation::Stepping;
    let button = if voice::allow::is_refused(text, can_change) {
        commands::Button::No
    } else if number.is_some_and(|number| voice::allow::is_allowed(text, number)) {
        commands::Button::Yes
    } else if question.theirs.is_some() && is_done {
        commands::Button::Done
    } else {
        if number.is_some_and(|number| voice::allow::is_a_guess(text, number)) {
            tracing::warn!("a yes with other digits");
            voice::allow::guessed();
            view::update(app, |view| view.takes_no_voice(question.id));
        }
        return false;
    };
    tracing::info!(?button, "a question was answered aloud");
    voice::show_request(app, text);
    commands::press(app, question.id, button);
    true
}

/// Whether it waits for a yes or a no.
pub fn is_asking_for_a_yes(app: &AppHandle) -> bool {
    view::read(app, |view| {
        view.question()
            .is_some_and(|question| !question.is_for_words())
    })
}

/// How the user answers a question that is not for words. `None` if there is none.
pub fn how_to_answer(app: &AppHandle) -> Option<&'static str> {
    let question = view::read(app, |view| view.question().cloned());
    let question = question.filter(|question| !question.is_for_words())?;
    let language = voice::language(app);
    Some(match &question.permission {
        _ if question.theirs == Some(Theirs::Surely) => language.do_it_yourself(),
        Some(permission) => language.how_to_allow(permission.number.is_some()),
        None => language.press_a_button(),
    })
}

/// Whether something that began then belongs to the request for the task that runs: the
/// user was still talking. Whoever has typed it was not.
pub fn has_just_begun(app: &AppHandle, at: Instant) -> bool {
    let task = app.state::<Current>().task();
    let task = task.filter(|task| !task.single && task.person.is_spoken());
    task.is_some_and(|task| at < task.began + STILL_TALKING)
}

/// The user has done the step that a guide shows them. `at` is when they said
/// so, or began to say it.
pub fn did_it(app: &AppHandle, at: Instant) {
    if let Some(task) = app.state::<Current>().task() {
        task.session.did_it(at);
    }
}

/// Shows the step of a guide again, and reads it out. Whoever asks for that
/// wants to hear it.
pub fn show_again(app: &AppHandle) {
    if !view::read(app, View::is_their_turn) {
        return;
    }
    marks::again(app);
    if let Some(step) = view::read(app, View::step_aloud) {
        voice::say(app, &step);
    }
    // Their next key is for the app, and not for the button they pressed.
    let app = app.clone();
    tauri::async_runtime::spawn(async move { give_keyboard_back(&app).await });
}

/// The user is stuck. The model explains the step in another way.
pub fn need_help(app: &AppHandle) {
    if let Some(task) = app.state::<Current>().task()
        && task.mode == ModeName::Guide
    {
        voice::hush(app);
        task.session.instruct(HELP.to_owned());
        task.resume(app);
    }
}

/// The user would rather have it done than do it: the same wish, once more and
/// in Control. Whoever has `said` so wants to hear how it goes. The button leaves that as it
/// was in the guide.
pub async fn do_it(app: &AppHandle, said: bool) -> Result<(), ModelsError> {
    let wish = view::read(app, |view| view.wish().to_owned());
    // Checked before anything ends.
    let text = commands::checked(&format!("{} {wish}", voice::DO_IT))?;
    let guide = app.state::<Current>().task();
    let spoken = said || guide.is_some_and(|task| task.person.is_spoken());
    stop(app);
    let start_waiting = Instant::now();
    while is_running(app) && start_waiting.elapsed() < TIME_FOR_A_STEP_TO_END {
        sleep(LOOK_AGAIN).await;
    }
    let told = Told {
        text,
        spoken,
        pointer: None,
    };
    start(app, told, ModeName::Control, false).await
}

/// The talk key went down or came up. Its keys are no step of a guide.
pub fn talks(app: &AppHandle, talking: bool) {
    if let Some(task) = app.state::<Current>().task() {
        task.session.talks(talking);
    }
}

/// Whether a guide is under way, so that "next", "again" and "help" are for it.
/// What comes at the wrong moment does nothing.
pub fn guides(app: &AppHandle) -> bool {
    view::read(app, View::guides)
}

/// Whether the last task was to show something, also if it is over.
pub fn has_guided(app: &AppHandle) -> bool {
    view::read(app, View::is_a_guide)
}

/// Whether the user is asked something that they can answer in words.
pub fn is_asking(app: &AppHandle) -> bool {
    view::read(app, View::is_asking)
}

/// Whether a guide waits for the user to come back from another app.
pub fn is_elsewhere(app: &AppHandle) -> bool {
    app.state::<Current>()
        .task()
        .is_some_and(|task| task.session.is_elsewhere())
}

/// The last step that the user said, if it was a moment ago.
pub fn last_spoken(app: &AppHandle) -> Option<Step> {
    let current = app.state::<Current>();
    let last = current.last.lock().unwrap_or_else(PoisonError::into_inner);
    last.as_ref()
        .filter(|(_, at)| at.elapsed() < TIME_TO_REPEAT)
        .map(|(step, _)| step.clone())
}

/// Waits for a step that was said a moment ago, but not for its question.
async fn after_step(app: &AppHandle) {
    let start = Instant::now();
    while situation(app) == Situation::Stepping && start.elapsed() < TIME_FOR_A_STEP_TO_END {
        sleep(LOOK_AGAIN).await;
    }
}

/// What the words "stop", "pause" and "continue" can mean right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    /// No task runs.
    Idle,
    Working,
    Paused,
    /// One step that the user said is being checked or carried out.
    Stepping,
}

pub fn situation(app: &AppHandle) -> Situation {
    match app.state::<Current>().task() {
        None => Situation::Idle,
        Some(task) if task.single => Situation::Stepping,
        Some(task) if task.session.is_paused() => Situation::Paused,
        Some(_) => Situation::Working,
    }
}

/// What a task needs before it can start.
struct Ready {
    planner: Choice,
    decider: Choice,
}

/// The chosen models. The error says what to set up.
fn ready(models: &Models) -> Result<Ready, ModelsError> {
    let choice = |role, name| {
        models.choice(role)?.ok_or_else(|| {
            ModelsError::Told(format!(
                "Choose a {name} model first: open Settings, then Models."
            ))
        })
    };
    Ok(Ready {
        planner: choice(Role::Planner, "Planner")?,
        decider: choice(Role::Decider, "Decider")?,
    })
}

/// Whether a task runs. A single step that was said is over in a moment and
/// is not one.
pub fn is_running(app: &AppHandle) -> bool {
    app.state::<Current>()
        .task()
        .is_some_and(|task| !task.single)
}

/// Whether it does anything at all, even if it is only one step.
pub fn is_at_work(app: &AppHandle) -> bool {
    app.state::<Current>().task().is_some()
}

/// Fails if something else is running, or if a newer version of this app is about to
/// take its place.
fn begin(app: &AppHandle, task: &Task) -> Result<(), ModelsError> {
    let current = app.state::<Current>();
    current.begin(task)?;
    // In this order, because the update looks for a task after it has announced
    // itself. So one of the two always sees the other.
    if update::is_installing(app) {
        current.end();
        return Err(ModelsError::Told(
            "Sky-Dev is being updated. Ask again when it has opened again.".to_owned(),
        ));
    }
    Ok(())
}

/// Whether nothing but the user's consent is missing for a task.
pub fn is_set_up(app: &AppHandle) -> bool {
    ready(&app.state::<Models>()).is_ok()
}

impl Ready {
    fn providers(&self) -> Vec<ProviderId> {
        let mut providers = vec![self.planner.provider, self.decider.provider];
        providers.dedup();
        providers
    }
}

/// The chosen models with the way to reach them, and how the user set Sky-Dev
/// up.
struct Prepared {
    ready: Ready,
    planner: Client,
    decider: Client,
    preferences: Preferences,
}

/// Everything a task needs before it can start. The error says what is
/// missing.
fn prepare(models: &Models) -> Result<Prepared, ModelsError> {
    let ready = ready(models)?;
    let preferences = Preferences::load(models)?;
    // Checked here as well as on the card: nothing is captured, sent or
    // touched without it.
    if !preferences.allowed {
        return Err(ModelsError::Told(
            "Sky-Dev may not do anything yet. Click it, then press Allow.".to_owned(),
        ));
    }
    Ok(Prepared {
        planner: models.client(ready.planner.provider)?,
        decider: models.client(ready.decider.provider)?,
        ready,
        preferences,
    })
}

/// If the user asked aloud, the questions and the result are read out as well. `goes_on`
/// says that Sky-Dev is just saying what it is about to do.
async fn start(
    app: &AppHandle,
    told: Told,
    mode: ModeName,
    goes_on: bool,
) -> Result<(), ModelsError> {
    let Told {
        text,
        spoken,
        pointer,
    } = told;
    let Prepared {
        ready,
        planner,
        decider,
        preferences,
    } = blocking(app, prepare).await?;
    let choices = preferences.choices;
    let (most_steps, most_time) = if mode == ModeName::Guide {
        (MOST_STEPS_OF_A_GUIDE, MOST_TIME_TO_GUIDE)
    } else {
        let minutes = u64::from(choices.most_minutes);
        (choices.most_steps, Duration::from_secs(minutes * 60))
    };

    let settings = Settings {
        planner_model: ready.planner.model.id.clone(),
        decider_model: ready.decider.model.id.clone(),
        most_steps,
        most_time,
        time_to_confirm: TIME_TO_CONFIRM,
        patience: PATIENCE,
        caution: preferences.caution,
        asks: preferences.asks,
        pace: choices.pace,
        instructions: choices.standing(),
        manner: talk::manner(app, &text).await,
        only_app: choices.only_app.as_ref().map(|app| app.name.clone()),
    };
    let person = PanelPerson::new(app.clone(), name(&text, &choices), ready, false, spoken);
    let task = Task::new(app, person, mode, false);
    task.used_panel();
    task.session.pointed_at(pointer);
    begin(app, &task)?;
    let language = voice::language(app);
    view::update(app, |view| view.start(&text, mode, language));
    voice::task_started(app, goes_on);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(id) = history::begin(&app, &choices, &text, mode).await {
            task.person.is_kept_as(id);
        }
        let ending = run(
            &app,
            &task,
            settings,
            &choices,
            Arc::new(planner),
            Arc::new(decider),
            &text,
        )
        .await;
        view::update(&app, |view| view.end(ending.worked, ending.text.clone()));
        let (wish, steps) = view::read(&app, |view| (view.wish().to_owned(), view.told()));
        // Whoever stops a task says nothing about how it is done.
        if !task.session.is_stopped() && may_teach_a_way(&wish, steps.len(), ending.worked) {
            memory::learn(
                &app,
                memory::Happened {
                    said: wish,
                    steps: steps.clone(),
                    answered: ending.text.clone(),
                    worked: ending.worked,
                    title: if task.person.kept().is_some() {
                        name(&text, &choices)
                    } else {
                        String::new()
                    },
                    kept: task.person.kept(),
                },
            );
        }
        if let Some(id) = task.person.kept() {
            history::end(&app, id, steps, ending.worked, ending.text.clone()).await;
        }
        app.state::<Current>().end();
        voice::task_ended(&app);
        talk::remember(&app, &text, &ending.text);
        // From here on, Stop finds no task and clears the screen by itself.
        // Until here, the work may have been over already when it came.
        if task.session.is_stopped() {
            marks::clear(&app);
        } else if task.person.is_spoken() {
            say_to_the_end(&app, &ending.text, ending.watching).await;
        }
    });
    Ok(())
}

/// Says something after a task. Esc twice cuts it short, for as long as it
/// takes.
async fn say_to_the_end(app: &AppHandle, text: &str, watching: Option<Arc<dyn Watching>>) {
    voice::say(app, text);
    if watching.is_some() {
        voice::until_quiet(app).await;
    }
}

/// How a task ended.
struct Ending {
    worked: bool,
    /// What to tell the user.
    text: String,
    /// Hears Esc for as long as somebody keeps it.
    watching: Option<Arc<dyn Watching>>,
}

impl Ending {
    /// It never began. The reason says what to do next.
    fn refused(reason: &str) -> Self {
        Self {
            worked: false,
            text: reason.to_owned(),
            watching: None,
        }
    }
}

/// Runs a task, and returns how it ended.
async fn run(
    app: &AppHandle,
    task: &Task,
    settings: Settings,
    choices: &Choices,
    planner: Arc<sky_providers::Client>,
    decider: Arc<sky_providers::Client>,
    text: &str,
) -> Ending {
    let turn = app.state::<Turn>();
    let Ok(_turn) = turn.0.try_lock() else {
        return Ending::refused(DOCTOR_IS_TESTING);
    };
    let watching = watch(app, task).await;
    if watching.is_none() {
        // Without a way to stop it at once, Sky-Dev does not touch the mouse.
        if task.mode == ModeName::Control {
            return Ending::refused(NO_ESC);
        }
        view::update(app, |view| {
            view.warn(if task.mode == ModeName::Guide {
                "Sky-Dev cannot notice your clicks on this computer. Say “done” after each step, or press “I did it”."
            } else {
                "Pressing Esc twice will not stop this. Say “stop”, or right-click the round agent and choose Stop."
            });
        });
    }
    if task.mode != ModeName::Preview {
        settings_window::hide(app);
    }
    marks::begin(app, task.mode);

    let provider = task.person.planner();
    let folder = history::folder_for_pictures(app, choices).await;
    let agent = Agent {
        planner,
        decider,
        desktop: Arc::new(ScreenDesktop::new(app.clone(), task, choices, folder)),
        person: task.person.clone(),
        mode: mode(app, task, choices.pace, watching.is_some()),
        settings,
    };
    let outcome = agent.run(text, &task.session).await;

    let_go(task).await;
    task.over.store(true, Ordering::Relaxed);
    let (worked, text) = describe(&outcome, provider);
    // Whoever stopped it knows that it stopped.
    marks::end(app, watching.clone(), !task.session.is_stopped()).await;
    Ending {
        worked,
        text,
        watching,
    }
}

/// Nothing may stay pressed, however the work ended.
async fn let_go(task: &Task) {
    let access = Arc::clone(&task.access);
    match tauri::async_runtime::spawn_blocking(move || access.let_go()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::error!(%error, "could not release the keys"),
        Err(error) => tracing::error!(%error, "could not release the keys"),
    }
    if let Some(pressed) = task.takeover().stop_pressed {
        tracing::info!(ms = pressed.elapsed().as_secs_f64() * 1000.0, "stopped");
    }
}

/// One step that the user asked for in so many words, such as "scroll down"
/// or "copy".
pub struct Spoken {
    pub step: Step,
    /// The words as they were heard.
    pub said: String,
    /// When they were understood.
    pub understood: Instant,
    /// Where the pointer was when they had been said, if the system told.
    pub pointer: Option<Point>,
}

/// Takes one step that the user said. No model plans it and none looks at
/// the screen, so it happens at once. It passes the same safety gate as
/// every other step, and Esc twice stops it. Returns once it has begun: what
/// came of it is shown where the card shows what was heard.
pub async fn take_spoken(app: &AppHandle, spoken: Spoken) -> Result<(), ModelsError> {
    let said = commands::checked(&spoken.said)?;
    after_step(app).await;
    let Prepared {
        ready,
        planner,
        decider,
        preferences,
    } = blocking(app, prepare).await?;
    // Where a task would only show something, so does a step. Otherwise the
    // keyboard and the wheel are used directly, also where a task would work in
    // the background: the words are meant for what the user is looking at.
    let chosen = preferences.mode;
    let mode = match chosen {
        ModeName::Preview | ModeName::Guide => ModeName::Preview,
        ModeName::Background | ModeName::Control => ModeName::Control,
    };
    // Whether there is an app or a window of that name only shows when it is
    // opened, and a preview opens nothing. A model's plan says more there.
    let names_something = matches!(
        spoken.step.action,
        Action::OpenApp(_) | Action::FocusWindow(_)
    );
    if mode == ModeName::Preview && names_something {
        return start(app, Told::spoken(said, spoken.pointer), chosen, false).await;
    }

    let settings = Settings {
        planner_model: ready.planner.model.id.clone(),
        decider_model: ready.decider.model.id.clone(),
        most_steps: 1,
        most_time: MOST_TIME_FOR_A_STEP,
        time_to_confirm: TIME_TO_CONFIRM,
        patience: PATIENCE,
        caution: preferences.caution,
        asks: preferences.asks,
        pace: preferences.choices.pace,
        // No model plans it.
        instructions: String::new(),
        manner: Manner::default(),
        only_app: None,
    };
    // It is in no history, so its words are not kept with what it has cost either.
    let person = PanelPerson::new(app.clone(), String::new(), ready, true, true);
    let task = Task::new(app, person, mode, true);
    // Whoever says "scroll down" may still be moving the pointer to where it
    // should happen. That is not taking over. A click or a key is.
    task.used_panel();
    begin(app, &task)?;
    let current = app.state::<Current>();
    *current.last.lock().unwrap_or_else(PoisonError::into_inner) =
        Some((spoken.step.clone(), Instant::now()));
    // An answer that is still on the screen would be in the way.
    marks::clear(app);
    view::update(app, View::makes_room);
    // What was being said belongs to what came before.
    voice::hush(app);

    let app = app.clone();
    let pointer = spoken.pointer;
    let by_pointer = matches!(
        spoken.step.action,
        Action::Click { .. } | Action::Scroll { .. }
    );
    tauri::async_runtime::spawn(async move {
        let (taken, watching) = take(
            &app,
            &task,
            settings,
            Arc::new(planner),
            Arc::new(decider),
            spoken,
        )
        .await;
        app.state::<Current>().end();
        // "Open the letter from Monday" names no app. A model can work out
        // what was meant.
        let unknown = matches!(
            taken,
            Ok(Taken::NotDone(Refusal::Failed(
                PlatformError::NoSuchApp(_) | PlatformError::NoSuchWindow { .. }
            )))
        );
        let (note, aloud) = if unknown {
            let told = Told::spoken(said.clone(), pointer);
            match start(&app, told, voice::mode_for(&said, chosen), false).await {
                // The card shows the task now.
                Ok(()) => return,
                Err(error) => (error.to_string(), true),
            }
        } else {
            taken.map_or_else(
                |why| (why.to_owned(), true),
                |taken| explain(taken, chosen, by_pointer),
            )
        };
        if !aloud || task.session.is_stopped() {
            voice::show_note(&app, note);
            return;
        }
        voice::show_answer(&app, &note, false);
        say_to_the_end(&app, &note, watching).await;
    });
    Ok(())
}

/// How a step that was said ended, or why it did not begin, and what still
/// hears Esc.
type TakenAndWatched = (Result<Taken, &'static str>, Option<Arc<dyn Watching>>);

async fn take(
    app: &AppHandle,
    task: &Task,
    settings: Settings,
    planner: Arc<Client>,
    decider: Arc<Client>,
    spoken: Spoken,
) -> TakenAndWatched {
    let turn = app.state::<Turn>();
    let Ok(_turn) = turn.0.try_lock() else {
        return (Err(DOCTOR_IS_TESTING), None);
    };
    let watching = watch(app, task).await;
    // Without a way to stop it at once, Sky-Dev does not touch the keyboard.
    if watching.is_none() && task.mode == ModeName::Control {
        return (Err(NO_ESC), None);
    }
    let acts = task.mode == ModeName::Control;
    let by = if matches!(spoken.step.action, Action::Click { .. }) {
        By::Pointer(spoken.pointer)
    } else {
        By::Keyboard
    };
    let agent = Agent {
        planner,
        decider,
        desktop: Arc::new(SpokenDesktop::new(app.clone(), acts, by)),
        person: task.person.clone(),
        mode: mode(app, task, Pace::default(), watching.is_some()),
        settings,
    };
    let taken = agent
        .take(spoken.step, &spoken.said, spoken.understood, &task.session)
        .await;
    let_go(task).await;
    task.over.store(true, Ordering::Relaxed);
    (Ok(taken), watching)
}

/// What came of a step that was said, and what to do about it. `chosen` is what is
/// set in the settings, and `by_pointer` says that the step was for whatever is under the
/// pointer. The second value says whether that is worth reading out: what happened as it
/// was said, and what the user did themselves, is not.
fn explain(taken: Taken, chosen: ModeName, by_pointer: bool) -> (String, bool) {
    let refusal = match taken {
        Taken::Done(description) => return (format!("Done: {description}."), false),
        Taken::Shown(report) if [ModeName::Preview, ModeName::Guide].contains(&chosen) => {
            let name = if chosen == ModeName::Guide {
                "Guide"
            } else {
                "Preview"
            };
            let caution = if report.for_the_user {
                " Sky-Dev would leave this to you.".to_owned()
            } else {
                report.would_ask.map_or_else(String::new, |reason| {
                    format!(" Sky-Dev would ask you first, because {reason}.")
                })
            };
            let shown = format!(
                "{name}: {}. Nothing was changed.{caution} Choose Control in the settings to have it done.",
                report.description
            );
            return (shown, true);
        }
        Taken::Shown(report) => return (format!("{}.", report.description), false),
        Taken::Stopped => return ("Stopped.".to_owned(), false),
        Taken::NotDone(refusal) => refusal,
    };
    let reason = match refusal {
        Refusal::HandOver => "passwords and codes are yours alone. Type it yourself.",
        // They said no themselves, or were not there to say yes.
        Refusal::NotAllowed => return ("Not done: you did not allow it.".to_owned(), false),
        Refusal::TakenOver => "you were using the mouse or keyboard at that moment. Say it again.",
        Refusal::Failed(PlatformError::PasswordField) => {
            "that is a password field. Type in it yourself."
        }
        Refusal::Failed(PlatformError::InputRefused) => {
            "the window in front may belong to an app that runs as administrator. Do this step yourself, or open that app again without administrator rights."
        }
        Refusal::Failed(PlatformError::Interrupted) => {
            "you moved the mouse or used the computer in the middle of it. Say it again."
        }
        Refusal::Failed(PlatformError::OwnWindow) if by_pointer => {
            "the pointer is on a window of Sky-Dev, which it leaves alone. Move it to the window you mean, then say it again."
        }
        Refusal::Failed(PlatformError::OwnWindow) => {
            "you are in a window of Sky-Dev, which it leaves alone. Click the window you mean, then say it again."
        }
        Refusal::Failed(error) => return (error.to_string(), true),
        // A single step asks for no other way of working. For anything that is
        // left, saying more is the way out.
        Refusal::NoPlace(_)
        | Refusal::Unclear
        | Refusal::NewWish
        | Refusal::NoControl
        | Refusal::KeepsControl => {
            "Sky-Dev could not tell what that would do. Say what you want in a full sentence."
        }
    };
    (format!("Not done: {reason}"), true)
}

/// `can_stop` says whether Esc is heard. Without that, nothing here uses the
/// mouse.
fn mode(app: &AppHandle, task: &Task, pace: Pace, can_stop: bool) -> Mode {
    // Whatever uses the mouse has to stay clear of our own windows.
    let with_mouse = |hands: Arc<dyn Hands>| -> Arc<dyn Hands> {
        Arc::new(KeepsAside {
            app: app.clone(),
            hands,
        })
    };
    match task.mode {
        ModeName::Preview => Mode::Preview,
        ModeName::Guide => Mode::Guide,
        ModeName::Control => {
            let hands = ControlHands::new(Arc::clone(&task.access)).at(pace);
            // Nothing looks at the screen after a step that was said.
            let hands = if task.single { hands.at_once() } else { hands };
            Mode::Control(with_mouse(Arc::new(hands)))
        }
        ModeName::Background => {
            let control = || -> Arc<dyn Hands> {
                let hands = ControlHands::new(Arc::clone(&task.access)).at(pace);
                let hands = with_mouse(Arc::new(hands));
                Arc::new(HandedOver::new(Arc::clone(&task.background), hands))
            };
            Mode::Background {
                hands: task.background.clone(),
                control: can_stop.then(control),
            }
        }
    }
}

fn describe(outcome: &Outcome, planner: ProviderId) -> (bool, String) {
    let message = match outcome {
        Outcome::Finished(summary) => return (true, summary.clone()),
        Outcome::Stopped => "Stopped.".to_owned(),
        Outcome::TooManySteps(steps) => {
            format!("Stopped after {steps} steps without finishing. Try again with a smaller task.")
        }
        Outcome::TooMuchTime(time) => format!(
            "Stopped after {} minutes without finishing. Try again with a smaller task.",
            time.as_secs() / 60
        ),
        Outcome::Stuck => {
            "The model got stuck. Say it differently, or choose a more capable Planner.".to_owned()
        }
        Outcome::NobodyThere(time) => format!(
            "Nothing happened for {} minutes, so Sky-Dev ended the guide. Ask again to go on.",
            time.as_secs() / 60
        ),
        Outcome::BudgetSpent => {
            "Stopped, because your budget for today is used up. You can change it in Settings, under Usage.".to_owned()
        }
        Outcome::PlannerFailed(error) => error.explain(planner),
        Outcome::ScreenFailed(error) => error.to_string(),
    };
    (false, message)
}

/// Listens for Esc and for the user taking over. `None` if the system does
/// not allow it.
async fn watch(app: &AppHandle, task: &Task) -> Option<Arc<dyn Watching>> {
    let (handle, watched) = (app.clone(), task.clone());
    let watching = System::run(app, move |platform| {
        platform
            .watch
            .start(Box::new(move |event| on_event(&handle, &watched, event)))
    });
    watching
        .await
        .inspect_err(|error| tracing::warn!(%error, "cannot listen for Esc"))
        .ok()
        .map(Arc::from)
}

/// Listens for Esc while Sky-Dev thinks about something, and there is no task yet. `None`
/// if the system does not allow it.
pub async fn hears_esc(app: &AppHandle, cancel: &CancellationToken) -> Option<Box<dyn Watching>> {
    let (handle, cancel) = (app.clone(), cancel.clone());
    let watch = Mutex::new(TakeoverWatch::default());
    let watching = System::run(app, move |platform| {
        platform.watch.start(Box::new(move |event| {
            let mut watch = watch.lock().unwrap_or_else(PoisonError::into_inner);
            if watch.react(event) == Some(Reaction::Stop) {
                cancel.cancel();
                // Also a task that has just begun. Not on the thread that the system waits
                // for.
                let app = handle.clone();
                tauri::async_runtime::spawn(async move { stop(&app) });
            }
        }))
    });
    watching
        .await
        .inspect_err(|error| tracing::warn!(%error, "cannot listen for Esc"))
        .ok()
}

/// Runs on the system's input thread, so it must be quick.
fn on_event(app: &AppHandle, task: &Task, event: UserEvent) {
    if event.in_our_window && matches!(event.input, UserInput::KeyDown { .. }) {
        IS_WRITING.store(true, Ordering::Relaxed);
    }
    if task.over.load(Ordering::Relaxed) {
        // The answer is still being read out, or is about to be.
        if task.takeover().watch.react(event) == Some(Reaction::Stop) {
            task.session.stop();
            hush_soon(app);
        }
        marks::touched(app, event);
        return;
    }
    if task.mode == ModeName::Guide {
        task.session.notice(event);
        if event.input == UserInput::Wheel {
            marks::scrolled(app, event);
        }
    }
    let mut takeover = task.takeover();
    match takeover.watch.react(event) {
        Some(Reaction::Stop) => {
            takeover.stop_pressed.get_or_insert(event.at);
            task.session.stop();
            // Nor does Sky-Dev finish its sentence.
            hush_soon(app);
        }
        Some(Reaction::Pause) if !task.leaves_input_to_user() => {
            let is_paused = task.session.is_paused();
            takeover.uses_the_computer(event, is_paused);
            if !is_paused {
                task.session.pause();
                tauri::async_runtime::spawn(paused(app.clone(), task.clone()));
            }
        }
        _ => {}
    }
}

/// Not on the thread that the system waits for.
fn hush_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { voice::hush(&app) });
}

async fn paused(app: AppHandle, task: Task) {
    tracing::info!("paused, because the user took over");
    // Two hands on one mouse do not go well, so otherwise the user says when
    // to go on.
    let continues_alone = task.mode == ModeName::Preview;
    view::update(&app, |view| {
        // By now they may have clicked the agent, or have said "continue".
        if task.session.is_paused() {
            view.pause(continues_alone && !task.takeover().held);
        }
    });
    marks::draw_soon(&app);
    if !continues_alone {
        return;
    }
    while task.session.is_paused() {
        let (last_use, held) = {
            let takeover = task.takeover();
            (takeover.last_use, takeover.held)
        };
        if held {
            return;
        }
        let still_for = last_use.map_or(STILL, |last| last.elapsed());
        if still_for >= STILL {
            task.session.resume();
        } else {
            sleep(STILL - still_for).await;
        }
    }
    // The user may have started again in this very moment.
    if !task.session.is_paused() {
        view::update(&app, view::View::resume);
    }
}

/// How the user sees a task in the list of usage. Whoever keeps no history finds
/// nothing there that says what it was.
fn name(text: &str, choices: &Choices) -> String {
    if choices.keeps_history {
        shorten(text)
    } else {
        String::new()
    }
}

fn shorten(text: &str) -> String {
    match text.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_for_our_own_window_says_how_to_choose_another_one() {
        for (by_pointer, how) in [
            (true, "Move it to the window you mean"),
            (false, "Click the window you mean"),
        ] {
            let refused = Taken::NotDone(Refusal::Failed(PlatformError::OwnWindow));
            let (said, aloud) = explain(refused, ModeName::Control, by_pointer);
            assert!(said.contains(how) && aloud, "{said}");
        }
    }
}
