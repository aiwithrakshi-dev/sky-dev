//! Runs tasks: connects the agent in `sky-core` to this computer, the chosen
//! models and the panel.

mod aside;
pub mod commands;
mod desktop;
mod person;
mod view;

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use sky_core::{
    Access, Action, Agent, BackgroundHands, ControlHands, HandedOver, Hands, Mode, Outcome,
    Reaction, Refusal, Session, Settings, Step, Taken, TakeoverWatch,
};
use sky_platform::{PlatformError, UserEvent, Watching};
use sky_providers::{Client, ProviderId};
use tauri::{AppHandle, Manager};
use tokio::time::sleep;

use crate::{
    doctor::Turn,
    models::{Choice, Models, ModelsError, Role, blocking},
    overlay,
    platform::System,
    preferences::{ModeName, Preferences},
    settings_window, voice,
};
use aside::KeepsAside;
use desktop::{KeyboardDesktop, ScreenDesktop};
use person::PanelPerson;
use view::View;

const MOST_STEPS: u32 = 40;
const MOST_TIME: Duration = Duration::from_secs(10 * 60);
const TIME_TO_CONFIRM: Duration = Duration::from_secs(30);
/// One step that was said, with the question it may come with.
const MOST_TIME_FOR_A_STEP: Duration = Duration::from_secs(60);
/// A preview goes on by itself once the user has been still for this long.
/// It changes nothing, so there is nothing to be careful about.
const STILL: Duration = Duration::from_secs(2);
/// A step that was said is over in a moment. What comes right after it waits
/// this long for that, and is not turned away.
const TIME_FOR_A_STEP_TO_END: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(20);
/// How the user sees a task in the list of usage.
const LONGEST_NAME: usize = 60;
const DOCTOR_IS_TESTING: &str = "Doctor is testing Sky-Dev right now. Try again when it is done.";
const NO_ESC: &str = "Sky-Dev cannot hear the Esc key, so it did not start in Control mode. Open Settings, then Doctor, and check the permissions.";

/// The task that is running, and what the panel shows.
#[derive(Default)]
pub struct Current {
    task: Mutex<Option<Task>>,
    view: Mutex<View>,
}

#[derive(Clone)]
struct Task {
    session: Arc<Session>,
    person: Arc<PanelPerson>,
    takeover: Arc<Mutex<Takeover>>,
    mode: ModeName,
    background: Arc<BackgroundHands>,
    access: Arc<Access>,
    /// One step that the user said, without a plan. The bar keeps showing
    /// what was there before.
    single: bool,
}

#[derive(Default)]
struct Takeover {
    watch: TakeoverWatch,
    /// When the user last did something in another app.
    last_use: Option<Instant>,
    /// The user pressed Pause.
    held: bool,
    stop_pressed: Option<Instant>,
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
        tracing::info!("paused with the button");
        self.used_panel();
        self.takeover().held = true;
        self.session.pause();
        view::update(app, |view| view.pause(false));
    }

    fn resume(&self, app: &AppHandle) {
        tracing::info!("resumed");
        self.used_panel();
        self.takeover().held = false;
        self.session.resume();
        view::update(app, view::View::resume);
    }

    /// Whether the mouse and keyboard are the user's own during this task.
    fn leaves_input_to_user(&self) -> bool {
        self.mode == ModeName::Background && self.background.in_background()
    }

    /// The user is dealing with us, so that is not taking over.
    fn used_panel(&self) {
        self.takeover().watch.used_our_window(Instant::now());
    }
}

/// Stops the running task, if there is one, and whatever Sky-Dev is saying.
pub fn stop(app: &AppHandle) {
    voice::hush(app);
    let Some(task) = app.state::<Current>().task() else {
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

/// Changes the running task. It goes on with the new instruction at once.
/// `spoken` says how the user asked, which is how they are answered.
pub fn tell(app: &AppHandle, text: &str, spoken: bool) -> Result<(), ModelsError> {
    let text = commands::checked(text)?;
    let task = app
        .state::<Current>()
        .task()
        .ok_or_else(|| ModelsError::Told("That task has already ended.".to_owned()))?;
    // A single step has no plan that could change.
    if task.single {
        return Err(ModelsError::Told(task.is_busy().to_owned()));
    }
    task.person.set_spoken(spoken);
    task.session.instruct(text);
    task.resume(app);
    Ok(())
}

/// Starts a task the user asked for by voice, the way the bar is set.
pub async fn start_spoken(app: &AppHandle, text: &str) -> Result<(), ModelsError> {
    let text = commands::checked(text)?;
    after_step(app).await;
    let mode = blocking(app, |models| Ok(Preferences::load(models)?.mode)).await?;
    start(app, text, mode, true).await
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
    // Checked here as well as in the bar: nothing is captured, sent or
    // touched without it.
    if !preferences.allowed {
        return Err(ModelsError::Told(
            "Press Allow in the Sky-Dev bar first.".to_owned(),
        ));
    }
    Ok(Prepared {
        planner: models.client(ready.planner.provider)?,
        decider: models.client(ready.decider.provider)?,
        ready,
        preferences,
    })
}

/// `spoken` says whether the user asked aloud. Then the questions and the
/// result are read out as well.
async fn start(
    app: &AppHandle,
    text: String,
    mode: ModeName,
    spoken: bool,
) -> Result<(), ModelsError> {
    let Prepared {
        ready,
        planner,
        decider,
        preferences,
    } = blocking(app, move |models| {
        let mut prepared = prepare(models)?;
        prepared.preferences.mode = mode;
        prepared.preferences.save(models)?;
        Ok(prepared)
    })
    .await?;

    let settings = Settings {
        planner_model: ready.planner.model.id.clone(),
        decider_model: ready.decider.model.id.clone(),
        most_steps: MOST_STEPS,
        most_time: MOST_TIME,
        time_to_confirm: TIME_TO_CONFIRM,
        caution: preferences.caution,
    };
    let person = PanelPerson::new(app.clone(), shorten(&text), ready, false, spoken);
    let task = Task::new(app, person, mode, false);
    task.used_panel();
    app.state::<Current>().begin(&task)?;
    view::update(app, |view| view.start(&text, mode));
    voice::task_started(app);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let ending = run(
            &app,
            &task,
            settings,
            Arc::new(planner),
            Arc::new(decider),
            &text,
        )
        .await;
        // Whoever stopped it knows that it stopped.
        let answer = (task.person.is_spoken() && !ending.stopped).then(|| ending.text.clone());
        view::update(&app, |view| view.end(ending.worked, ending.text));
        app.state::<Current>().end();
        voice::task_ended(&app);
        if let Some(answer) = answer {
            voice::say(&app, &answer);
        }
    });
    Ok(())
}

/// How a task ended.
struct Ending {
    worked: bool,
    /// What to tell the user.
    text: String,
    /// The user ended it.
    stopped: bool,
}

impl Ending {
    /// It never began. The reason says what to do next.
    fn refused(reason: &str) -> Self {
        Self {
            worked: false,
            text: reason.to_owned(),
            stopped: false,
        }
    }
}

/// Runs a task, and returns how it ended.
async fn run(
    app: &AppHandle,
    task: &Task,
    settings: Settings,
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
            view.warn("Pressing Esc twice will not stop this. Use the Stop button.");
        });
    }
    if task.mode != ModeName::Preview {
        settings_window::hide(app);
    }
    let overlays = match overlay::open(app, overlay::Kind::Agent).await {
        Ok(overlays) => overlays.unwrap_or_default(),
        Err(error) => {
            // The panel still shows every step.
            tracing::error!(%error, "could not open the overlay");
            Vec::new()
        }
    };

    let provider = task.person.planner();
    let agent = Agent {
        planner,
        decider,
        desktop: Arc::new(ScreenDesktop::new(app.clone(), overlays.clone(), task)),
        person: task.person.clone(),
        mode: mode(app, task, watching.is_some()),
        settings,
    };
    let outcome = agent.run(text, &task.session).await;

    let_go(task).await;
    drop(watching);
    overlay::close(overlays);
    let (worked, text) = describe(&outcome, provider);
    Ending {
        worked,
        text,
        stopped: outcome == Outcome::Stopped,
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
}

/// Takes one step that the user said. No model plans it and none looks at
/// the screen, so it happens at once. It passes the same safety gate as
/// every other step, and Esc twice stops it. Returns once it has begun: what
/// came of it is shown where the bar shows what it heard.
pub async fn take_spoken(app: &AppHandle, spoken: Spoken) -> Result<(), ModelsError> {
    let said = commands::checked(&spoken.said)?;
    after_step(app).await;
    let Prepared {
        ready,
        planner,
        decider,
        preferences,
    } = blocking(app, prepare).await?;
    // A preview stays one. Otherwise the keyboard and the wheel are used
    // directly, also where a task would work in the background: the words
    // are meant for what the user is looking at.
    let mode = if preferences.mode == ModeName::Preview {
        ModeName::Preview
    } else {
        ModeName::Control
    };
    // Whether there is an app or a window of that name only shows when it is
    // opened, and a preview opens nothing. A model's plan says more there.
    let names_something = matches!(
        spoken.step.action,
        Action::OpenApp(_) | Action::FocusWindow(_)
    );
    if mode == ModeName::Preview && names_something {
        return start(app, said, preferences.mode, true).await;
    }

    let settings = Settings {
        planner_model: ready.planner.model.id.clone(),
        decider_model: ready.decider.model.id.clone(),
        most_steps: 1,
        most_time: MOST_TIME_FOR_A_STEP,
        time_to_confirm: TIME_TO_CONFIRM,
        caution: preferences.caution,
    };
    let person = PanelPerson::new(app.clone(), shorten(&said), ready, true, true);
    let task = Task::new(app, person, mode, true);
    // Whoever says "scroll down" may still be moving the pointer to where it
    // should happen. That is not taking over. A click or a key is.
    task.used_panel();
    app.state::<Current>().begin(&task)?;
    // What was being said belongs to what came before.
    voice::hush(app);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let taken = take(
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
            match start(&app, said.clone(), preferences.mode, true).await {
                // The bar shows the task now.
                Ok(()) => return,
                Err(error) => (error.to_string(), true),
            }
        } else {
            taken.map_or_else(|why| (why.to_owned(), true), |taken| explain(taken, mode))
        };
        if aloud {
            voice::say(&app, &note);
        }
        voice::told(&app, &said, note);
    });
    Ok(())
}

/// Takes the step, and returns how it ended or why it did not begin.
async fn take(
    app: &AppHandle,
    task: &Task,
    settings: Settings,
    planner: Arc<Client>,
    decider: Arc<Client>,
    spoken: Spoken,
) -> Result<Taken, &'static str> {
    let turn = app.state::<Turn>();
    let Ok(_turn) = turn.0.try_lock() else {
        return Err(DOCTOR_IS_TESTING);
    };
    let watching = watch(app, task).await;
    // Without a way to stop it at once, Sky-Dev does not touch the keyboard.
    if watching.is_none() && task.mode == ModeName::Control {
        return Err(NO_ESC);
    }
    let acts = task.mode == ModeName::Control;
    let agent = Agent {
        planner,
        decider,
        desktop: Arc::new(KeyboardDesktop::new(app.clone(), acts)),
        person: task.person.clone(),
        mode: mode(app, task, watching.is_some()),
        settings,
    };
    let taken = agent
        .take(spoken.step, &spoken.said, spoken.understood, &task.session)
        .await;
    let_go(task).await;
    drop(watching);
    Ok(taken)
}

/// What came of a step that was said, and what to do about it. The second
/// value says whether that is worth reading out: what happened as it was
/// said, and what the user did themselves, is not.
fn explain(taken: Taken, mode: ModeName) -> (String, bool) {
    let refusal = match taken {
        Taken::Done(description) => return (format!("Done: {description}."), false),
        Taken::Shown(report) if mode == ModeName::Preview => {
            let caution = if report.for_the_user {
                " Sky-Dev would leave this to you.".to_owned()
            } else {
                report.would_ask.map_or_else(String::new, |reason| {
                    format!(" Sky-Dev would ask you first, because {reason}.")
                })
            };
            let shown = format!(
                "Preview: {}. Nothing was changed.{caution} Choose Control in the options to have it done.",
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
        Refusal::Failed(PlatformError::Interrupted) => {
            "you used the computer in the middle of it. Say it again."
        }
        Refusal::Failed(PlatformError::OwnWindow) => {
            "the pointer is on a window of Sky-Dev, which it leaves alone. Move it to the window you mean, then say it again."
        }
        Refusal::Failed(error) => return (error.to_string(), true),
        // A single step names no place and asks for no other way of working,
        // so these do not come up. Saying more is the way out of all of them.
        Refusal::NoPlace(_) | Refusal::Unclear | Refusal::NoControl | Refusal::KeepsControl => {
            "Sky-Dev could not tell what that would do. Say what you want in a full sentence."
        }
    };
    (format!("Not done: {reason}"), true)
}

/// `can_stop` says whether Esc is heard. Without that, nothing here uses the
/// mouse.
fn mode(app: &AppHandle, task: &Task, can_stop: bool) -> Mode {
    // Whatever uses the mouse has to stay clear of our own windows.
    let with_mouse = |hands: Arc<dyn Hands>| -> Arc<dyn Hands> {
        Arc::new(KeepsAside {
            app: app.clone(),
            hands,
        })
    };
    match task.mode {
        ModeName::Preview => Mode::Preview,
        ModeName::Control => {
            let hands = ControlHands::new(Arc::clone(&task.access));
            // Nothing looks at the screen after a step that was said.
            let hands = if task.single { hands.at_once() } else { hands };
            Mode::Control(with_mouse(Arc::new(hands)))
        }
        ModeName::Background => Mode::Background {
            hands: task.background.clone(),
            control: can_stop
                .then(|| with_mouse(Arc::new(HandedOver::new(Arc::clone(&task.background))))),
        },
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
        Outcome::PlannerFailed(error) => error.explain(planner),
        Outcome::ScreenFailed(error) => error.to_string(),
    };
    (false, message)
}

/// Listens for Esc and for the user taking over. `None` if the system does
/// not allow it.
async fn watch(app: &AppHandle, task: &Task) -> Option<Box<dyn Watching>> {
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
}

/// Runs on the system's input thread, so it must be quick.
fn on_event(app: &AppHandle, task: &Task, event: UserEvent) {
    let mut takeover = task.takeover();
    match takeover.watch.react(event) {
        Some(Reaction::Stop) => {
            takeover.stop_pressed.get_or_insert(event.at);
            task.session.stop();
        }
        Some(Reaction::Pause) if !task.leaves_input_to_user() => {
            takeover.last_use = Some(event.at);
            if !task.session.is_paused() {
                task.session.pause();
                tauri::async_runtime::spawn(paused(app.clone(), task.clone()));
            }
        }
        _ => {}
    }
}

async fn paused(app: AppHandle, task: Task) {
    tracing::info!("paused, because the user took over");
    // Two hands on one mouse do not go well, so otherwise the user says when
    // to go on.
    let continues_alone = task.mode == ModeName::Preview;
    view::update(&app, |view| view.pause(continues_alone));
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

fn shorten(text: &str) -> String {
    match text.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}
