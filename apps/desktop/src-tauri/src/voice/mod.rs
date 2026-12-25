//! Listening: the microphone, the talk key, and what spoken words do.
//!
//! Sound leaves this computer only as speech that was just detected, and only
//! to the Transcriber the user chose. Nothing that was said is kept or logged.

pub mod commands;
mod shortcut;
mod words;

use std::{
    collections::VecDeque,
    fmt,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sky_platform::{Access, Permission};
use sky_providers::{CancellationToken, Client, ProviderError, Timing, Transcriber, Usage};
use sky_voice::{Heard, Microphone, Pace, Utterance, VoiceError};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    sync::mpsc,
    time::{sleep, timeout},
};

use crate::{
    agent::{self, Situation},
    models::{self, Choice, Models, ModelsError, Role, blocking},
    panel,
    platform::System,
    preferences::Preferences,
};
use words::{Action, Why};

pub use shortcut::{resume as resume_shortcut, start, suspend as suspend_shortcut};

const SETTING: &str = "voice";
/// Tells the panel whether Sky-Dev listens.
const EVENT: &str = "voice";
/// Tells the panel how loud it is, many times a second.
const LEVEL_EVENT: &str = "voice-level";
/// How speech-to-text shows up in the list of usage.
const TASK: &str = "Voice";
/// Listening for a request ends by itself after this long without speech.
const QUIET: Duration = Duration::from_secs(20);
/// More speech than this in a minute is a room full of sound, not requests.
const MOST_A_MINUTE: usize = 12;
const MINUTE: Duration = Duration::from_secs(60);
/// How long the system's own question about the microphone may stay open.
const TIME_TO_ALLOW: Duration = Duration::from_secs(60);
const LOOK_AGAIN: Duration = Duration::from_millis(300);
/// A word for a running task is understood quickly, or it is too late.
const TIME_FOR_A_COMMAND: Duration = Duration::from_secs(15);
/// How often the things that depend on time are looked at.
const TICK: Duration = Duration::from_millis(500);
/// How long after the talk key came up its words may still arrive.
const KEY_GRACE: Duration = Duration::from_secs(3);
/// Fingers leave the keys of a shortcut one after the other. Sky-Dev presses
/// none of its own until this long after the talk key came up.
const LET_GO: Duration = Duration::from_millis(150);
/// Someone who keeps the talk key down is saying the next thing.
const TIME_TO_LET_GO: Duration = Duration::from_secs(30);
const KEY_LOOK_AGAIN: Duration = Duration::from_millis(20);

/// How the user wants to talk to Sky-Dev.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceSettings {
    /// Held down to talk.
    pub shortcut: String,
    /// Listen as soon as the bar opens.
    pub on_open: bool,
    /// Go on listening for "stop", "pause" and "continue" during a task.
    pub while_working: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            shortcut: "Ctrl+Space".to_owned(),
            on_open: true,
            while_working: true,
        }
    }
}

impl VoiceSettings {
    pub fn load(models: &Models) -> models::Result<Self> {
        Ok(models.database.setting(SETTING)?.unwrap_or_default())
    }

    pub fn save(&self, models: &Models) -> models::Result<()> {
        Ok(models.database.save_setting(SETTING, self)?)
    }
}

/// What the panel shows about listening.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    state: State,
    /// The talk key is down.
    held: bool,
    /// What was understood, when there is something to say about it.
    heard: Option<String>,
    /// What Sky-Dev made of it, or what came of it.
    note: Option<String>,
    problem: Option<Problem>,
}

/// What someone said does not belong in a log.
impl fmt::Debug for VoiceView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VoiceView")
            .field("state", &self.state)
            .field("held", &self.held)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum State {
    #[default]
    Off,
    /// The microphone is being opened.
    Starting,
    Listening,
    /// Someone is speaking.
    Hearing,
    /// What was said is being turned into text.
    Understanding,
}

/// Why Sky-Dev does not listen, and what would help.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Problem {
    text: String,
    help: Help,
}

/// What the panel offers to do about a problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Help {
    /// Trying again is all there is.
    Retry,
    /// The user has not said yet that Sky-Dev may listen.
    Agree,
    /// Something has to be chosen or fixed in the settings.
    Settings,
    /// The system keeps the microphone from Sky-Dev.
    Microphone,
}

impl Problem {
    fn new(text: impl Into<String>, help: Help) -> Self {
        Self {
            text: text.into(),
            help,
        }
    }

    fn not_agreed() -> Self {
        Self::new("Sky-Dev may not listen yet. Allow it first.", Help::Agree)
    }

    fn no_model() -> Self {
        Self::new(
            "Choose a Transcriber model first: open Settings, then Models.",
            Help::Settings,
        )
    }

    fn device(error: &VoiceError) -> Self {
        let help = if *error == VoiceError::NotAllowed {
            Help::Microphone
        } else {
            Help::Retry
        };
        Self::new(error.to_string(), help)
    }

    fn provider(error: &ProviderError, choice: &Choice) -> Self {
        let help = match error {
            // Nothing the settings would change.
            ProviderError::RateLimited { .. }
            | ProviderError::Overloaded
            | ProviderError::Unreachable
            | ProviderError::TimedOut
            | ProviderError::Interrupted => Help::Retry,
            _ => Help::Settings,
        };
        Self::new(error.explain(choice.provider), help)
    }

    /// For the log, where the name of a microphone does not belong.
    const fn kind(&self) -> &'static str {
        match self.help {
            Help::Retry => "failed",
            Help::Agree => "not agreed to",
            Help::Settings => "not set up",
            Help::Microphone => "not allowed by the system",
        }
    }
}

/// Whether Sky-Dev listens, and why.
#[derive(Default)]
pub struct Voice(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    settings: VoiceSettings,
    /// Why the talk key does not work, if it does not.
    shortcut_problem: Option<String>,

    /// The user asked for it, or opened the bar. Lasts until one request.
    by_user: bool,
    /// A task runs, and a word may stop it.
    for_task: bool,
    key_down: bool,
    /// What was said with the talk key down is still on its way.
    key_speech: bool,
    key_released: Option<Instant>,
    /// The last try did not work. The next one waits for the user.
    refused: bool,
    /// The user is waiting to see whether it works.
    asked: bool,

    open: Option<Open>,
    opening: bool,
    /// Goes up whenever the microphone opens or closes. What belongs to an
    /// earlier turn is dropped.
    turn: u64,
    hearing: bool,
    /// Utterances that are being turned into text.
    pending: u32,
    view: VoiceView,
    /// What the panel was told last.
    shown: VoiceView,
}

struct Open {
    microphone: Microphone,
    /// Ends what is on its way to the provider.
    cancel: CancellationToken,
}

/// What speech is sent with.
struct Speech {
    client: Client,
    choice: Choice,
    cancel: CancellationToken,
}

/// What came of something that was said.
enum Outcome {
    /// It was done, or there was nothing to do.
    Done,
    /// The user should see what Sky-Dev made of it.
    Told { heard: String, note: String },
    /// Listening cannot go on.
    Failed(Problem),
}

impl Voice {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Inner {
    fn wanted(&self) -> bool {
        !self.refused && (self.by_user || self.for_task || self.key_down || self.key_speech)
    }

    /// Opens or closes the microphone to match what is wanted, and tells the
    /// panel.
    fn settle(&mut self, app: &AppHandle) {
        let wanted = self.wanted();
        if wanted && self.open.is_none() && !self.opening {
            self.opening = true;
            self.turn += 1;
            self.view = VoiceView::default();
            tauri::async_runtime::spawn(open(app.clone(), self.turn));
        } else if !wanted && (self.open.is_some() || self.opening) {
            self.close();
        }
        if let Some(open) = &self.open {
            // During a task only a word or two is expected.
            open.microphone.set_pace(if self.for_task {
                Pace::Word
            } else {
                Pace::Sentence
            });
        }
        self.publish(app);
    }

    fn close(&mut self) {
        if let Some(open) = self.open.take() {
            open.cancel.cancel();
            tracing::info!("stopped listening");
        }
        self.opening = false;
        self.turn += 1;
        self.hearing = false;
        self.pending = 0;
        self.asked = false;
        self.key_speech = false;
    }

    /// The user has read what there was to read.
    fn put_away(&mut self) {
        self.view.heard = None;
        self.view.note = None;
        self.view.problem = None;
    }

    /// Gives up listening. `show` says whether the user has to know why.
    fn refuse(&mut self, problem: Problem, show: bool) {
        self.by_user = false;
        self.for_task = false;
        self.refused = true;
        self.close();
        if show {
            self.view.problem = Some(problem);
        }
    }

    fn publish(&mut self, app: &AppHandle) {
        self.view.state = if self.open.is_none() {
            if self.opening {
                State::Starting
            } else {
                State::Off
            }
        } else if self.hearing {
            State::Hearing
        } else if self.pending > 0 {
            State::Understanding
        } else {
            State::Listening
        };
        self.view.held = self.key_down && self.open.is_some();
        if self.view == self.shown {
            return;
        }
        self.shown = self.view.clone();
        if let Err(error) = app.emit_to(panel::LABEL, EVENT, self.view.clone()) {
            tracing::error!(%error, "could not tell the panel about listening");
        }
    }
}

fn with<T>(app: &AppHandle, read: impl FnOnce(&mut Inner) -> T) -> T {
    let voice = app.state::<Voice>();
    let mut inner = voice.lock();
    read(&mut inner)
}

/// Changes why Sky-Dev listens, and does what follows from that.
fn change(app: &AppHandle, change: impl FnOnce(&mut Inner)) {
    with(app, |inner| {
        change(inner);
        inner.settle(app);
    });
}

/// The same, for something that belongs to one turn of listening. Returns
/// whether that turn is still going on.
fn during(app: &AppHandle, turn: u64, change: impl FnOnce(&mut Inner)) -> bool {
    with(app, |inner| {
        if inner.turn != turn {
            return false;
        }
        change(inner);
        inner.settle(app);
        // The change may have ended it.
        inner.turn == turn
    })
}

pub fn view(app: &AppHandle) -> VoiceView {
    with(app, |inner| inner.view.clone())
}

/// The keys that are held down to talk, as they are printed on a keyboard.
pub fn shortcut(app: &AppHandle) -> String {
    shortcut::name(&talk_keys(app))
}

/// The same keys, as the system reads them.
fn talk_keys(app: &AppHandle) -> String {
    with(app, |inner| inner.settings.shortcut.clone())
}

/// The bar came up. That is when people say what they want.
pub fn pill_opened(app: &AppHandle) {
    // A task has its own listening, for the words that stop it.
    if agent::is_running(app) {
        return;
    }
    change(app, |inner| {
        if inner.settings.on_open {
            inner.refused = false;
            inner.by_user = true;
        }
    });
}

pub fn pill_hidden(app: &AppHandle) {
    change(app, |inner| inner.by_user = false);
}

pub fn task_started(app: &AppHandle) {
    change(app, |inner| {
        inner.by_user = false;
        if inner.settings.while_working {
            inner.refused = false;
            inner.for_task = true;
        }
    });
}

/// Nothing goes on listening after a task by itself.
pub fn task_ended(app: &AppHandle) {
    change(app, |inner| {
        inner.by_user = false;
        inner.for_task = false;
    });
}

/// Stops listening, whatever it was for.
pub fn stop(app: &AppHandle) {
    change(app, |inner| {
        inner.by_user = false;
        inner.for_task = false;
        inner.key_speech = false;
    });
}

/// The talk key went down or came up. The system calls this, so it has to be
/// quick.
pub fn key(app: &AppHandle, down: bool) {
    let changed = with(app, |inner| {
        // Some systems repeat the press while the key stays down.
        if inner.key_down == down {
            return false;
        }
        inner.key_down = down;
        if down {
            inner.refused = false;
            inner.asked = true;
            inner.key_speech = true;
            if let Some(open) = &inner.open {
                open.microphone.hold();
            }
        } else {
            inner.key_released = Some(Instant::now());
            match &inner.open {
                Some(open) => open.microphone.release(),
                // It came up before the microphone was open, so nothing was
                // heard.
                None => inner.key_speech = false,
            }
        }
        inner.settle(app);
        true
    });
    if changed && down {
        // Shows that Sky-Dev listens, and what it makes of the words.
        panel::show(app);
    }
}

/// What the system says about the microphone. `None` if it does not say.
pub async fn microphone_access(app: &AppHandle) -> Option<Access> {
    System::run(app, |platform| Ok(platform.permissions.list()))
        .await
        .ok()?
        .into_iter()
        .find(|status| status.permission == Permission::Microphone)
        .map(|status| status.access)
}

/// Waits for the system's own permission, and asks for it the first time.
/// `wanted` says whether anyone is still waiting.
pub async fn system_allows(app: &AppHandle, wanted: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    let mut asked = false;
    loop {
        match microphone_access(app).await {
            // A system that does not list it has nothing to refuse.
            Some(Access::Granted) | None => return true,
            Some(Access::Denied) => return false,
            Some(Access::NotAsked) => {}
        }
        if !asked {
            asked = true;
            let request = System::run(app, |platform| {
                platform.permissions.request(Permission::Microphone)
            });
            if let Err(error) = request.await {
                tracing::warn!(%error, "could not ask for the microphone");
                return false;
            }
        }
        if !wanted() || started.elapsed() >= TIME_TO_ALLOW {
            return false;
        }
        sleep(LOOK_AGAIN).await;
    }
}

/// Opens the microphone for one turn of listening.
async fn open(app: AppHandle, turn: u64) {
    let opened = try_open(&app, turn).await;
    with(&app, |inner| {
        if inner.turn != turn {
            // Nobody wants it any more. Dropping the microphone closes it.
            return;
        }
        inner.opening = false;
        match opened {
            Ok(open) => {
                if inner.key_down {
                    open.microphone.hold();
                }
                inner.open = Some(open);
                tracing::info!("listening");
            }
            Err(problem) => {
                tracing::info!(reason = problem.kind(), "not listening");
                // Only someone who asked wants to know why not.
                let show = inner.asked;
                inner.refuse(problem, show);
            }
        }
        inner.settle(&app);
    });
}

async fn try_open(app: &AppHandle, turn: u64) -> Result<Open, Problem> {
    let (choice, client) = blocking(app, |models| {
        let preferences = Preferences::load(models)?;
        if !(preferences.allowed && preferences.hears) {
            return Ok(Err(Problem::not_agreed()));
        }
        let Some(choice) = models.choice(Role::Transcriber)? else {
            return Ok(Err(Problem::no_model()));
        };
        match models.client(choice.provider) {
            Ok(client) => Ok(Ok((choice, client))),
            // A key or an address is missing.
            Err(ModelsError::Told(text)) => Ok(Err(Problem::new(text, Help::Settings))),
            Err(error) => Err(error),
        }
    })
    .await
    .map_err(|error| Problem::new(error.to_string(), Help::Retry))??;

    let still_wanted = || with(app, |inner| inner.turn == turn);
    if !system_allows(app, still_wanted).await {
        return Err(Problem::device(&VoiceError::NotAllowed));
    }

    let (events, heard) = mpsc::unbounded_channel();
    let microphone = tauri::async_runtime::spawn_blocking(move || {
        Microphone::open(move |event| {
            // Nobody listens once the microphone is closed.
            let _ = events.send(event);
        })
    })
    .await
    .map_err(|error| {
        tracing::error!(%error, "opening the microphone was interrupted");
        Problem::device(&VoiceError::NoAnswer)
    })?
    .map_err(|error| Problem::device(&error))?;

    let cancel = CancellationToken::new();
    let speech = Speech {
        client,
        choice,
        cancel: cancel.clone(),
    };
    tauri::async_runtime::spawn(hear(app.clone(), turn, heard, speech));
    Ok(Open { microphone, cancel })
}

/// Follows one open microphone until it closes.
async fn hear(
    app: AppHandle,
    turn: u64,
    mut events: mpsc::UnboundedReceiver<Heard>,
    speech: Speech,
) {
    // One after the other: "pause" and then "continue" must not swap.
    let (said, queue) = mpsc::unbounded_channel();
    tauri::async_runtime::spawn(understand_all(app.clone(), turn, queue, speech));

    let mut last_speech = Instant::now();
    let mut looked = Instant::now();
    loop {
        let going = match timeout(TICK, events.recv()).await {
            // The microphone is closed.
            Ok(None) => false,
            Ok(Some(Heard::Level(level))) => {
                // The next one comes in a moment.
                let _ = app.emit_to(panel::LABEL, LEVEL_EVENT, level);
                true
            }
            Ok(Some(Heard::Started)) => {
                last_speech = Instant::now();
                during(&app, turn, |inner| {
                    inner.hearing = true;
                    inner.view.heard = None;
                    inner.view.note = None;
                })
            }
            Ok(Some(Heard::Dropped)) => during(&app, turn, |inner| {
                inner.hearing = false;
                if !inner.key_down {
                    inner.key_speech = false;
                }
            }),
            Ok(Some(Heard::Spoke(utterance))) => {
                last_speech = Instant::now();
                let going = during(&app, turn, |inner| {
                    inner.hearing = false;
                    inner.pending += 1;
                });
                // The other end is gone once listening has stopped.
                going && said.send((utterance, Instant::now())).is_ok()
            }
            Ok(Some(Heard::Failed(error))) => {
                let problem = Problem::device(&error);
                tracing::warn!(reason = problem.kind(), "the microphone failed");
                during(&app, turn, |inner| inner.refuse(problem, true));
                false
            }
            Err(_) => true,
        };
        if !going {
            return;
        }
        if looked.elapsed() < TICK {
            continue;
        }
        looked = Instant::now();
        let quiet = last_speech.elapsed() >= QUIET;
        let going = during(&app, turn, |inner| {
            let busy = inner.key_down || inner.hearing || inner.pending > 0;
            // Nobody said anything, so nobody is asking any more.
            if quiet && !busy {
                inner.by_user = false;
            }
            let late = inner
                .key_released
                .is_some_and(|released| released.elapsed() >= KEY_GRACE);
            if inner.key_speech && !busy && late {
                inner.key_speech = false;
            }
        });
        if !going {
            return;
        }
    }
}

/// Turns what was said into text, and acts on it.
async fn understand_all(
    app: AppHandle,
    turn: u64,
    mut queue: mpsc::UnboundedReceiver<(Utterance, Instant)>,
    speech: Speech,
) {
    let mut sent = VecDeque::new();
    while let Some((utterance, ended)) = queue.recv().await {
        if !with(&app, |inner| inner.turn == turn) {
            return;
        }
        let held = utterance.was_held();
        let outcome = understand(&app, &speech, &mut sent, &utterance, ended).await;
        let going = during(&app, turn, |inner| {
            inner.pending = inner.pending.saturating_sub(1);
            if held && !inner.key_down {
                inner.key_speech = false;
            }
            match outcome {
                Outcome::Done => {}
                Outcome::Told { heard, note } => {
                    inner.view.heard = Some(heard);
                    inner.view.note = Some(note);
                }
                Outcome::Failed(problem) => inner.refuse(problem, true),
            }
        });
        if !going {
            return;
        }
    }
}

async fn understand(
    app: &AppHandle,
    speech: &Speech,
    sent: &mut VecDeque<Instant>,
    utterance: &Utterance,
    ended: Instant,
) -> Outcome {
    let held = utterance.was_held();
    while sent
        .front()
        .is_some_and(|at: &Instant| at.elapsed() >= MINUTE)
    {
        sent.pop_front();
    }
    // What is said with the key down is always meant for Sky-Dev.
    if sent.len() >= MOST_A_MINUTE && !held {
        tracing::info!("too much sound to go on listening");
        return Outcome::Failed(Problem::new(
            format!(
                "There is too much sound here to listen all the time. Hold {} while you speak instead.",
                shortcut(app)
            ),
            Help::Retry,
        ));
    }
    sent.push_back(Instant::now());

    tracing::info!(
        speech_ms = utterance.duration().as_millis() as u64,
        waited_ms = ended.elapsed().as_millis() as u64,
        held,
        "sending speech"
    );
    let wav = utterance.wav();
    let request = speech
        .client
        .transcribe(&speech.choice.model.id, &wav, &speech.cancel);
    let transcript = if agent::situation(app) == Situation::Idle {
        request.await
    } else {
        timeout(TIME_FOR_A_COMMAND, request)
            .await
            .unwrap_or(Err(ProviderError::TimedOut))
    };
    let transcript = match transcript {
        Ok(transcript) => transcript,
        // Listening was turned off in the meantime.
        Err(ProviderError::Cancelled) => return Outcome::Done,
        Err(error) => {
            // The reason inside may quote the request, so it stays out.
            tracing::warn!(provider = speech.choice.provider.name(), %error, "provider error");
            return Outcome::Failed(Problem::provider(&error, &speech.choice));
        }
    };

    let arrived = Instant::now();
    let said = words::understand(&transcript.text, cfg!(target_os = "macos"));
    let action = words::decide(agent::situation(app), said, held);
    let name = action.name();
    let outcome = act(app, action, transcript.text.trim(), arrived).await;
    tracing::info!(
        action = name,
        act_ms = arrived.elapsed().as_secs_f64() * 1000.0,
        since_speech_ms = ended.elapsed().as_millis() as u64,
        "voice command"
    );
    record(app, speech, transcript.usage, transcript.timing).await;
    outcome
}

/// `heard` is what the user said, for when they have to see it again, and
/// `understood` is when Sky-Dev knew.
async fn act(app: &AppHandle, action: Action, heard: &str, understood: Instant) -> Outcome {
    let told = |note: String| Outcome::Told {
        heard: heard.to_owned(),
        note,
    };
    match action {
        Action::Take(step) => {
            let Some(understood) = talk_key_is_up(app, understood).await else {
                return told(format!(
                    "Let go of {} first, then say it again.",
                    shortcut(app)
                ));
            };
            let spoken = agent::Spoken {
                step,
                said: heard.to_owned(),
                understood,
            };
            match agent::take_spoken(app, spoken).await {
                // What came of it follows when it is done.
                Ok(()) => Outcome::Done,
                Err(error) => told(error.to_string()),
            }
        }
        Action::Stop => {
            agent::stop(app);
            Outcome::Done
        }
        Action::Pause => {
            agent::pause(app);
            Outcome::Done
        }
        Action::Resume => {
            agent::resume(app);
            Outcome::Done
        }
        Action::Start(text) => match agent::start_spoken(app, &text).await {
            // The bar shows the task now.
            Ok(()) => Outcome::Done,
            Err(error) => told(error.to_string()),
        },
        Action::Tell(text) => match agent::tell(app, &text) {
            Ok(()) => told("Sky-Dev is changing the task.".to_owned()),
            Err(error) => told(error.to_string()),
        },
        Action::Ignore(Why::Nothing) => Outcome::Done,
        Action::Ignore(Why::TooShort) => told(format!(
            "Say a little more, or hold {} while you speak.",
            shortcut(app)
        )),
        Action::Ignore(Why::NeedsKey) => told(format!(
            "Hold {} while you speak to change the task. Without it, Sky-Dev follows only stop, pause and continue.",
            shortcut(app)
        )),
    }
}

/// Sky-Dev's own keys would mix with the talk key while that is down: "page
/// down" with Ctrl held changes the tab instead. Waits until the talk key has
/// been up for a moment. Returns when the words can be acted on, which is
/// `understood` if there was nothing to wait for. `None` if the key stays
/// down.
async fn talk_key_is_up(app: &AppHandle, understood: Instant) -> Option<Instant> {
    let start = Instant::now();
    let mut waited = false;
    loop {
        let (down, released) = with(app, |inner| (inner.key_down, inner.key_released));
        let wait = if down {
            KEY_LOOK_AGAIN
        } else {
            match released.map(|released| released.elapsed()) {
                Some(up_for) if up_for < LET_GO => LET_GO - up_for,
                _ if waited => return Some(Instant::now()),
                _ => return Some(understood),
            }
        };
        if start.elapsed() >= TIME_TO_LET_GO {
            return None;
        }
        waited = true;
        sleep(wait).await;
    }
}

/// Shows what came of something that was said, next to the words.
pub fn told(app: &AppHandle, heard: &str, note: String) {
    change(app, |inner| {
        inner.view.heard = Some(heard.to_owned());
        inner.view.note = Some(note);
    });
}

async fn record(app: &AppHandle, speech: &Speech, usage: Usage, timing: Timing) {
    models::log_speed("speech", &speech.choice, timing);
    let choice = speech.choice.clone();
    let recorded = blocking(app, move |models| models.record(TASK, &choice, usage)).await;
    if let Err(error) = recorded {
        tracing::error!(%error, "could not record what speech-to-text used");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem() -> Problem {
        Problem::new("It does not work.", Help::Retry)
    }

    #[test]
    fn the_talk_key_is_ctrl_space_until_the_user_changes_it() {
        let fresh: VoiceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(fresh, VoiceSettings::default());
        assert_eq!(fresh.shortcut, "Ctrl+Space");
        assert!(fresh.on_open && fresh.while_working);

        let changed: VoiceSettings =
            serde_json::from_str(r#"{"shortcut":"Alt+F8","onOpen":false}"#).unwrap();
        assert_eq!(changed.shortcut, "Alt+F8");
        assert!(!changed.on_open && changed.while_working);
    }

    #[test]
    fn nothing_is_listened_for_without_a_reason() {
        assert!(!Inner::default().wanted());
        let reasons: [fn(&mut Inner); 4] = [
            |inner| inner.by_user = true,
            |inner| inner.for_task = true,
            |inner| inner.key_down = true,
            |inner| inner.key_speech = true,
        ];
        for reason in reasons {
            let mut inner = Inner::default();
            reason(&mut inner);
            assert!(inner.wanted());
            // After a failure it does not try again by itself.
            inner.refused = true;
            assert!(!inner.wanted());
        }
    }

    #[test]
    fn giving_up_ends_every_reason_but_the_key_that_is_held() {
        let mut inner = Inner {
            by_user: true,
            for_task: true,
            key_down: true,
            key_speech: true,
            asked: true,
            opening: true,
            pending: 2,
            hearing: true,
            turn: 7,
            ..Inner::default()
        };
        inner.refuse(problem(), true);
        assert!(!inner.wanted());
        assert!(!inner.by_user && !inner.for_task && !inner.key_speech);
        assert!(!inner.opening && !inner.hearing && !inner.asked);
        assert_eq!(inner.pending, 0);
        // Whatever still arrives from before is dropped.
        assert_eq!(inner.turn, 8);
        assert_eq!(inner.view.problem, Some(problem()));

        let mut quiet = Inner {
            by_user: true,
            ..Inner::default()
        };
        quiet.refuse(problem(), false);
        assert_eq!(quiet.view.problem, None);
    }

    #[test]
    fn what_was_said_stays_out_of_the_log() {
        let view = VoiceView {
            heard: Some("my bank password".to_owned()),
            note: Some("a note".to_owned()),
            ..VoiceView::default()
        };
        let logged = format!("{view:?}");
        assert!(!logged.contains("bank"), "{logged}");
        assert!(!logged.contains("note"), "{logged}");
    }

    #[test]
    fn the_panel_gets_what_it_needs() {
        let view = VoiceView {
            state: State::Understanding,
            held: true,
            heard: Some("Hello".to_owned()),
            note: None,
            problem: Some(Problem::no_model()),
        };
        assert_eq!(
            serde_json::to_value(view).unwrap(),
            serde_json::json!({
                "state": "understanding",
                "held": true,
                "heard": "Hello",
                "note": null,
                "problem": {
                    "text": "Choose a Transcriber model first: open Settings, then Models.",
                    "help": "settings",
                },
            })
        );
    }

    #[test]
    fn a_problem_says_what_would_help() {
        assert_eq!(Problem::not_agreed().help, Help::Agree);
        assert_eq!(
            Problem::device(&VoiceError::NotAllowed).help,
            Help::Microphone
        );
        assert_eq!(Problem::device(&VoiceError::Busy).help, Help::Retry);
        assert_eq!(
            Problem::device(&VoiceError::NoMicrophone).text,
            VoiceError::NoMicrophone.to_string()
        );
    }
}
