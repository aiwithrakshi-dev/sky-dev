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
    Access, Agent, BackgroundHands, ControlHands, HandedOver, Hands, Mode, Outcome, Reaction,
    Session, Settings, TakeoverWatch,
};
use sky_platform::{UserEvent, Watching};
use sky_providers::ProviderId;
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
use desktop::ScreenDesktop;
use person::PanelPerson;
use view::View;

const MOST_STEPS: u32 = 40;
const MOST_TIME: Duration = Duration::from_secs(10 * 60);
const TIME_TO_CONFIRM: Duration = Duration::from_secs(30);
/// A preview goes on by itself once the user has been still for this long.
/// It changes nothing, so there is nothing to be careful about.
const STILL: Duration = Duration::from_secs(2);
/// How the user sees a task in the list of usage.
const LONGEST_NAME: usize = 60;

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
        if current.is_some() {
            return Err(ModelsError::Told(
                "Sky-Dev is still working. Stop that task first.".to_owned(),
            ));
        }
        *current = Some(task.clone());
        Ok(())
    }

    fn end(&self) {
        *self.task.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Task {
    fn takeover(&self) -> std::sync::MutexGuard<'_, Takeover> {
        self.takeover.lock().unwrap_or_else(PoisonError::into_inner)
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

/// Stops the running task, if there is one.
pub fn stop(app: &AppHandle) {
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
pub fn tell(app: &AppHandle, text: &str) -> Result<(), ModelsError> {
    let text = commands::checked(text)?;
    let task = app
        .state::<Current>()
        .task()
        .ok_or_else(|| ModelsError::Told("That task has already ended.".to_owned()))?;
    task.session.instruct(text);
    task.resume(app);
    Ok(())
}

/// Starts a task the user asked for by voice, the way the bar is set.
pub async fn start_spoken(app: &AppHandle, text: &str) -> Result<(), ModelsError> {
    let text = commands::checked(text)?;
    let mode = blocking(app, |models| Ok(Preferences::load(models)?.mode)).await?;
    start(app, text, mode).await
}

/// What the words "stop", "pause" and "continue" can mean right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    /// No task runs.
    Idle,
    Working,
    Paused,
}

pub fn situation(app: &AppHandle) -> Situation {
    match app.state::<Current>().task() {
        None => Situation::Idle,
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

pub fn is_running(app: &AppHandle) -> bool {
    app.state::<Current>().task().is_some()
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

async fn start(app: &AppHandle, text: String, mode: ModeName) -> Result<(), ModelsError> {
    let (ready, planner, decider, preferences) = blocking(app, move |models| {
        let ready = ready(models)?;
        let mut preferences = Preferences::load(models)?;
        // Checked here as well as in the bar: nothing is captured, sent or
        // touched without it.
        if !preferences.allowed {
            return Err(ModelsError::Told(
                "Press Allow in the Sky-Dev bar first.".to_owned(),
            ));
        }
        let planner = models.client(ready.planner.provider)?;
        let decider = models.client(ready.decider.provider)?;
        preferences.mode = mode;
        preferences.save(models)?;
        Ok((ready, planner, decider, preferences))
    })
    .await?;

    let name = shorten(&text);
    let settings = Settings {
        planner_model: ready.planner.model.id.clone(),
        decider_model: ready.decider.model.id.clone(),
        most_steps: MOST_STEPS,
        most_time: MOST_TIME,
        time_to_confirm: TIME_TO_CONFIRM,
        caution: preferences.caution,
    };
    let session = Arc::<Session>::default();
    let access = Arc::new(Access::new(System::platform(app), Arc::clone(&session)));
    let task = Task {
        session,
        person: Arc::new(PanelPerson::new(app.clone(), name, ready)),
        takeover: Arc::default(),
        mode,
        background: Arc::new(BackgroundHands::new(Arc::clone(&access))),
        access,
    };
    task.used_panel();
    app.state::<Current>().begin(&task)?;
    view::update(app, |view| view.start(&text, mode));
    voice::task_started(app);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let outcome = run(
            &app,
            &task,
            settings,
            Arc::new(planner),
            Arc::new(decider),
            &text,
        )
        .await;
        view::update(&app, |view| view.end(outcome));
        app.state::<Current>().end();
        voice::task_ended(&app);
    });
    Ok(())
}

/// Runs a task, and returns whether it worked and what to tell the user.
async fn run(
    app: &AppHandle,
    task: &Task,
    settings: Settings,
    planner: Arc<sky_providers::Client>,
    decider: Arc<sky_providers::Client>,
    text: &str,
) -> (bool, String) {
    let turn = app.state::<Turn>();
    let Ok(_turn) = turn.0.try_lock() else {
        return (
            false,
            "Doctor is testing Sky-Dev right now. Try again when it is done.".to_owned(),
        );
    };
    let watching = watch(app, task).await;
    if watching.is_none() {
        // Without a way to stop it at once, Sky-Dev does not touch the mouse.
        if task.mode == ModeName::Control {
            return (
                false,
                "Sky-Dev cannot hear the Esc key, so it did not start in Control mode. Open Settings, then Doctor, and check the permissions.".to_owned(),
            );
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

    // Nothing may stay pressed, however the task ended.
    let access = Arc::clone(&task.access);
    match tauri::async_runtime::spawn_blocking(move || access.let_go()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::error!(%error, "could not release the keys"),
        Err(error) => tracing::error!(%error, "could not release the keys"),
    }
    if let Some(pressed) = task.takeover().stop_pressed {
        tracing::info!(ms = pressed.elapsed().as_secs_f64() * 1000.0, "stopped");
    }
    drop(watching);
    overlay::close(overlays);
    describe(&outcome, provider)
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
        ModeName::Control => Mode::Control(with_mouse(Arc::new(ControlHands::new(Arc::clone(
            &task.access,
        ))))),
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
