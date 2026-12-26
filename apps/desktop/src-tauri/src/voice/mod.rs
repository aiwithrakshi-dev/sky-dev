//! Listening and speaking: the microphone, the talk key, what spoken words
//! do, and what Sky-Dev says aloud.
//!
//! Sound leaves this computer only as speech that was just detected, and only
//! to the Transcriber the user chose. If that is this computer, it does not
//! leave at all. Nothing that was said is kept or logged. Sky-Dev speaks with
//! the system's own voice, which sends nothing anywhere.

pub mod commands;
mod shortcut;
mod words;

use std::{
    collections::VecDeque,
    fmt, mem,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sky_core::{SystemSpeaker, aloud};
use sky_platform::{Access, Permission, Point};
use sky_providers::{CancellationToken, ProviderError, Speaker, Timing, Usage};
use sky_voice::{Heard, Microphone, Pace, Utterance, VoiceError};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    sync::mpsc,
    time::{sleep, timeout},
};

use crate::{
    agent::{self, Situation, Told},
    models::{self, Listener, Models, ModelsError, blocking},
    panel,
    platform::System,
    preferences::Preferences,
};
use words::{Action, Now, Why};

pub use shortcut::{resume as resume_shortcut, start, suspend as suspend_shortcut};
pub use words::{DO_IT, mode_for};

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
/// Nobody says anything in less. Pressing the talk key only for a moment is
/// how the bar gets the keyboard.
const TAP: Duration = Duration::from_millis(300);
/// How long Sky-Dev's voice is still in the room, and on its way through the
/// loudspeaker and the microphone, after it has said the last word.
const ECHO: Duration = Duration::from_millis(700);
/// How many of the last things Sky-Dev said it remembers the time of. What
/// was heard meanwhile may still be waiting to be looked at.
const SPOKE_KEPT: usize = 8;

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
    /// Say answers aloud to someone who asked aloud.
    pub speaks: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            shortcut: "Ctrl+Space".to_owned(),
            on_open: true,
            while_working: true,
            speaks: true,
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
    /// Sky-Dev is saying something aloud.
    speaking: bool,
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
            .field("speaking", &self.speaking)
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
            "To talk to Sky-Dev, open Settings, then Models. Download a speech model there, or choose a Transcriber.",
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

    fn not_understood(error: &ProviderError, listener: &Listener) -> Self {
        let help = match (listener, error) {
            // Nothing the settings would change.
            (
                Listener::Provider { .. },
                ProviderError::RateLimited { .. }
                | ProviderError::Overloaded
                | ProviderError::Unreachable
                | ProviderError::TimedOut
                | ProviderError::Interrupted,
            ) => Help::Retry,
            _ => Help::Settings,
        };
        Self::new(listener.explain(error), help)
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
    /// The user has pressed Pause, and did not want to be heard until they go
    /// on.
    paused: bool,
    key_down: bool,
    /// What was said with the talk key down is still on its way.
    key_speech: bool,
    key_released: Option<Instant>,
    key_pressed: Option<Instant>,
    /// There was something on the screen to clear when the talk key went down.
    /// The key itself may have taken it away.
    saw_marks: bool,
    /// The last try did not work. The next one waits for the user.
    refused: bool,
    /// The user is waiting to see whether it works.
    asked: bool,

    open: Option<Open>,
    opening: bool,
    /// Goes up whenever the microphone opens or closes. What belongs to an
    /// earlier turn is dropped.
    turn: u64,
    /// Since when someone has been speaking.
    hearing: Option<Instant>,
    /// Utterances that are being turned into text.
    pending: u32,

    /// What is being said aloud.
    speaking: Option<Speaking>,
    /// How many things were said aloud. The end of an earlier one must not
    /// be taken for the end of a later one.
    said: u64,
    /// When Sky-Dev spoke lately, the latest last.
    spoke: VecDeque<Spoke>,

    view: VoiceView,
    /// What the panel was told last.
    shown: VoiceView,
}

struct Open {
    microphone: Microphone,
    /// Ends what is being turned into text.
    cancel: CancellationToken,
}

struct Speaking {
    /// Which of the things that were said this is.
    id: u64,
    /// Ends it in the middle of a word.
    cancel: CancellationToken,
}

/// A stretch of time in which Sky-Dev spoke. Its voice reaches its own
/// microphone.
#[derive(Clone, Copy)]
struct Spoke {
    from: Instant,
    /// `None` while it is still speaking.
    until: Option<Instant>,
}

/// Something the microphone took for speech, and when.
struct Said {
    utterance: Utterance,
    /// When the microphone noticed the beginning of it.
    began: Instant,
    /// When it had been quiet for long enough to be sure of the end.
    ended: Instant,
    /// Where the pointer was then, for someone who says "click here".
    pointer: Option<Point>,
}

/// Who turns speech into text while one microphone is open.
struct Speech {
    listener: Listener,
    cancel: CancellationToken,
}

/// What came of something that was said.
enum Outcome {
    /// It was done, or there was nothing to do.
    Done,
    /// The user should see what Sky-Dev made of it. `aloud` if it is an
    /// answer to something they asked for, and not a hint about listening.
    Told {
        heard: String,
        note: String,
        aloud: bool,
    },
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
        self.hearing = None;
        self.pending = 0;
        self.asked = false;
        self.key_speech = false;
    }

    /// Ends what is being said aloud, in the middle of a word.
    fn hush(&mut self) {
        if let Some(speaking) = self.speaking.take() {
            speaking.cancel.cancel();
            self.ended_speaking();
        }
    }

    fn began_speaking(&mut self) {
        self.spoke.push_back(Spoke {
            from: Instant::now(),
            until: None,
        });
        if self.spoke.len() > SPOKE_KEPT {
            self.spoke.pop_front();
        }
    }

    fn ended_speaking(&mut self) {
        if let Some(spoke) = self.spoke.back_mut() {
            spoke.until.get_or_insert_with(Instant::now);
        }
    }

    /// Whether the microphone took in sound, from `from` until `until`,
    /// while Sky-Dev spoke or while its voice was still in the room. That is
    /// its own voice, or someone talking over it, and neither is a request.
    fn heard_itself(&self, from: Instant, until: Instant) -> bool {
        self.spoke.iter().any(|spoke| {
            let quiet_again = spoke.until.map(|until| until + ECHO);
            until > spoke.from && quiet_again.is_none_or(|quiet| from < quiet)
        })
    }

    /// Whether Sky-Dev's own voice is in what the microphone has heard of the
    /// one who is speaking now, or would get into what is said next.
    fn is_mixed_with_its_own(&self, now: Instant) -> bool {
        self.heard_itself(self.hearing.unwrap_or(now), now)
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
        } else if self.hearing.is_some() {
            State::Hearing
        } else if self.pending > 0 {
            State::Understanding
        } else {
            State::Listening
        };
        self.view.held = self.key_down && self.open.is_some();
        self.view.speaking = self.speaking.is_some();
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

/// Whoever puts the bar away has heard enough.
pub fn pill_hidden(app: &AppHandle) {
    change(app, |inner| {
        inner.by_user = false;
        inner.hush();
    });
}

pub fn task_started(app: &AppHandle) {
    change(app, |inner| {
        inner.by_user = false;
        inner.paused = false;
        // What was being said belongs to what came before.
        inner.hush();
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
        inner.paused = false;
    });
}

/// The user has pressed Pause. Until they go on, only the talk key opens the
/// microphone.
pub fn task_paused(app: &AppHandle) {
    change(app, |inner| {
        // Some press it twice.
        inner.paused |= mem::take(&mut inner.for_task);
        inner.by_user = false;
    });
}

/// The task goes on, and so does listening, if it did before.
pub fn task_resumed(app: &AppHandle) {
    change(app, |inner| {
        inner.for_task |= mem::take(&mut inner.paused);
    });
}

/// Someone else turns speech into text from now on. Whoever did it before gets
/// nothing more, not even what is being said at this moment.
pub fn listener_changed(app: &AppHandle) {
    change(app, |inner| {
        // It opens again if it is still wanted.
        if inner.open.is_some() || inner.opening {
            inner.close();
        }
    });
}

/// Stops listening, whatever it was for, and stops speaking.
pub fn stop(app: &AppHandle) {
    change(app, |inner| {
        inner.by_user = false;
        inner.for_task = false;
        inner.paused = false;
        inner.key_speech = false;
        inner.hush();
    });
}

/// Says something aloud in place of whatever was being said, if the user
/// wants answers read out. Returns at once. Nobody is talked over: while the
/// talk key is down, it is only shown.
pub fn say(app: &AppHandle, text: &str) {
    let Some(text) = aloud(text) else {
        return;
    };
    let begun = with(app, |inner| {
        if !inner.settings.speaks || inner.key_down {
            return None;
        }
        inner.hush();
        inner.said += 1;
        let cancel = CancellationToken::new();
        inner.speaking = Some(Speaking {
            id: inner.said,
            cancel: cancel.clone(),
        });
        inner.began_speaking();
        inner.settle(app);
        Some((inner.said, cancel))
    });
    let Some((id, cancel)) = begun else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let started = Instant::now();
        let speaker = SystemSpeaker::new(System::platform(&app));
        // What is said stays out of the log, like what is heard.
        match speaker.speak(&text, &cancel).await {
            Ok(()) => tracing::info!(
                letters = text.chars().count(),
                ms = started.elapsed().as_millis() as u64,
                cut_short = cancel.is_cancelled(),
                "spoke"
            ),
            Err(ProviderError::NoVoice(problem)) => tracing::warn!(problem, "could not speak"),
            Err(error) => tracing::warn!(%error, "could not speak"),
        }
        with(&app, |inner| {
            // Something else may be said by now.
            if inner
                .speaking
                .as_ref()
                .is_some_and(|speaking| speaking.id == id)
            {
                inner.speaking = None;
                inner.ended_speaking();
                inner.settle(&app);
            }
        });
    });
}

/// Returns once nothing is being said aloud.
pub async fn until_quiet(app: &AppHandle) {
    while with(app, |inner| inner.speaking.is_some()) {
        sleep(KEY_LOOK_AGAIN).await;
    }
}

/// Ends what is being said aloud.
pub fn hush(app: &AppHandle) {
    change(app, Inner::hush);
}

/// The talk key went down or came up. The system calls this, so it has to be
/// quick.
pub fn key(app: &AppHandle, down: bool) {
    let mut was_tapped = false;
    let saw_marks = down && agent::marks::were_there(app);
    let changed = with(app, |inner| {
        // Some systems repeat the press while the key stays down.
        if inner.key_down == down {
            return false;
        }
        inner.key_down = down;
        if down {
            let now = Instant::now();
            inner.key_pressed = Some(now);
            inner.saw_marks = saw_marks;
            // What Sky-Dev was saying is not what the user says.
            let anew = inner.is_mixed_with_its_own(now);
            // Whoever starts to talk does not want to be talked over.
            inner.hush();
            inner.refused = false;
            inner.asked = true;
            inner.key_speech = true;
            if let Some(open) = &inner.open {
                open.microphone.hold(anew);
            }
        } else {
            inner.key_released = Some(Instant::now());
            was_tapped = inner
                .key_pressed
                .take()
                .is_some_and(|pressed| pressed.elapsed() < TAP);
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
    if !changed {
        return;
    }
    agent::talks(app, down);
    if down {
        // Shows that Sky-Dev listens, and what it makes of the words.
        panel::show_for_talking(app);
    } else if was_tapped {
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
                    open.microphone.hold(false);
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
    let listener = blocking(app, |models| {
        let preferences = Preferences::load(models)?;
        if !(preferences.allowed && preferences.hears) {
            return Ok(Err(Problem::not_agreed()));
        }
        match models.listener() {
            Ok(Some(listener)) => Ok(Ok(listener)),
            Ok(None) => Ok(Err(Problem::no_model())),
            // A key, an address or a speech model is missing.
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
        listener,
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
    let mut began = last_speech;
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
                began = last_speech;
                during(&app, turn, |inner| {
                    inner.hearing = Some(began);
                    // Its own voice is no reason to take away what it is
                    // reading out.
                    if inner.speaking.is_none() {
                        inner.view.heard = None;
                        inner.view.note = None;
                    }
                })
            }
            Ok(Some(Heard::Dropped)) => during(&app, turn, |inner| {
                inner.hearing = None;
                if !inner.key_down {
                    inner.key_speech = false;
                }
            }),
            Ok(Some(Heard::Spoke(utterance))) => {
                last_speech = Instant::now();
                let pointer = System::run(&app, |platform| platform.input.pointer())
                    .await
                    .ok();
                let going = during(&app, turn, |inner| {
                    inner.hearing = None;
                    inner.pending += 1;
                });
                let said_now = Said {
                    utterance,
                    began,
                    ended: last_speech,
                    pointer,
                };
                // The other end is gone once listening has stopped.
                going && said.send(said_now).is_ok()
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
            let busy = inner.key_down || inner.hearing.is_some() || inner.pending > 0;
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
    mut queue: mpsc::UnboundedReceiver<Said>,
    speech: Speech,
) {
    speech.listener.prepare().await;
    let mut sent = VecDeque::new();
    while let Some(said) = queue.recv().await {
        if !with(&app, |inner| inner.turn == turn) {
            return;
        }
        let held = said.utterance.was_held();
        // The quiet that showed it was over is not part of it.
        let last_sound = said
            .ended
            .checked_sub(said.utterance.pause())
            .unwrap_or(said.ended);
        // With the talk key down, the user is the one who speaks.
        let own = !held && with(&app, |inner| inner.heard_itself(said.began, last_sound));
        let outcome = if own {
            tracing::info!("dropped what was heard while Sky-Dev spoke");
            Outcome::Done
        } else {
            understand(&app, &speech, &mut sent, &said).await
        };
        let mut answer = None;
        let going = during(&app, turn, |inner| {
            inner.pending = inner.pending.saturating_sub(1);
            if held && !inner.key_down {
                inner.key_speech = false;
            }
            match outcome {
                Outcome::Done => {}
                Outcome::Told { heard, note, aloud } => {
                    answer = aloud.then(|| note.clone());
                    inner.view.heard = Some(heard);
                    inner.view.note = Some(note);
                }
                Outcome::Failed(problem) => inner.refuse(problem, true),
            }
        });
        if !going {
            return;
        }
        if let Some(answer) = answer {
            say(&app, &answer);
        }
    }
}

async fn understand(
    app: &AppHandle,
    speech: &Speech,
    sent: &mut VecDeque<Instant>,
    said: &Said,
) -> Outcome {
    let (utterance, ended) = (&said.utterance, said.ended);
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
        listener = speech.listener.name(),
        "turning speech into text"
    );
    let wav = utterance.wav();
    let request = speech.listener.listen(&wav, &speech.cancel);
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
            tracing::warn!(listener = speech.listener.name(), %error, "speech was not understood");
            return Outcome::Failed(Problem::not_understood(&error, &speech.listener));
        }
    };

    let arrived = Instant::now();
    let saw_marks = held && with(app, |inner| inner.saw_marks);
    let now = Now {
        mac: cfg!(target_os = "macos"),
        guides: agent::guides(app),
        drawn: saw_marks || agent::marks::can_be_cleared(app),
        last: agent::last_spoken(app),
    };
    let meant = words::understand(&transcript.text, &now);
    let mut action = words::decide(agent::situation(app), meant, held);
    if held && (agent::is_asking(app) || agent::needs_a_button(app)) {
        action = action.answering(&transcript.text);
    } else if !held && agent::is_elsewhere(app) {
        action = action.heard_elsewhere();
    }
    let name = action.name();
    let heard = Words {
        text: transcript.text.trim(),
        began: said.began,
        pointer: said.pointer,
    };
    let outcome = act(app, action, &heard, arrived).await;
    tracing::info!(
        action = name,
        act_ms = arrived.elapsed().as_secs_f64() * 1000.0,
        since_speech_ms = ended.elapsed().as_millis() as u64,
        "voice command"
    );
    record(app, speech, transcript.usage, transcript.timing).await;
    outcome
}

/// What the user said.
struct Words<'a> {
    /// For when they have to see it again.
    text: &'a str,
    began: Instant,
    /// Where the pointer was when they had said it.
    pointer: Option<Point>,
}

/// `understood` is when Sky-Dev knew what was said.
async fn act(app: &AppHandle, action: Action, heard: &Words<'_>, understood: Instant) -> Outcome {
    // A hint about how to be heard. Reading it out would only add to the
    // sound in the room.
    let hint = |note: String| Outcome::Told {
        heard: heard.text.to_owned(),
        note,
        aloud: false,
    };
    // Why something that was asked for did not begin.
    let told = |note: String| Outcome::Told {
        heard: heard.text.to_owned(),
        note,
        aloud: true,
    };
    match action {
        Action::Take(step) => {
            let Some(understood) = talk_key_is_up(app, understood).await else {
                return hint(format!(
                    "Let go of {} first, then say it again.",
                    shortcut(app)
                ));
            };
            let spoken = agent::Spoken {
                step,
                said: heard.text.to_owned(),
                understood,
                pointer: heard.pointer,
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
        Action::Next => {
            // Said about the step before, it says nothing about this one.
            agent::did_it(app, heard.began);
            Outcome::Done
        }
        Action::Repeat => {
            agent::show_again(app);
            Outcome::Done
        }
        Action::Help => {
            agent::need_help(app);
            Outcome::Done
        }
        Action::Clear => {
            agent::marks::clear(app);
            Outcome::Done
        }
        Action::Start(text) => {
            match agent::start_spoken(app, Told::spoken(text, heard.pointer)).await {
                // The bar shows the task now.
                Ok(()) => Outcome::Done,
                Err(error) => told(error.to_string()),
            }
        }
        Action::Tell(text) => match agent::tell(app, &Told::spoken(text, heard.pointer)) {
            Ok(()) => hint("Sky-Dev has heard it, and goes on from there.".to_owned()),
            Err(error) => told(error.to_string()),
        },
        Action::Ignore(Why::Nothing) => Outcome::Done,
        Action::Ignore(Why::TooShort) => hint(format!(
            "Say a little more, or hold {} while you speak.",
            shortcut(app)
        )),
        Action::Ignore(Why::ClickNeedsKey) => hint(format!(
            "Hold {} while you say “click”. Then Sky-Dev clicks where your pointer is.",
            shortcut(app)
        )),
        Action::Ignore(Why::Elsewhere) => hint(format!(
            "The step is in another app, and Sky-Dev waits until you are back. To go on from here, hold {} and say it again.",
            shortcut(app)
        )),
        Action::Ignore(Why::NeedsKey) if agent::needs_a_button(app) => {
            hint("Sky-Dev waits for one of the buttons in the bar.".to_owned())
        }
        Action::Ignore(Why::NeedsKey) if agent::is_asking(app) => hint(format!(
            "Hold {} while you answer, or type it in the bar.",
            shortcut(app)
        )),
        Action::Ignore(Why::NeedsKey) => {
            let follows = if agent::guides(app) {
                "“next”, “again”, “help”, stop and pause"
            } else {
                "stop, pause and continue"
            };
            hint(format!(
                "Hold {} while you speak to change the task. Without it, Sky-Dev follows only {follows}.",
                shortcut(app)
            ))
        }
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
    speech.listener.log_speed("speech", timing);
    let used = speech.listener.used(TASK, usage);
    let recorded = blocking(app, move |models| Ok(models.database.add_usage(&used)?)).await;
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
        assert!(fresh.on_open && fresh.while_working && fresh.speaks);

        // Settings from before Sky-Dev could speak say nothing about it.
        let changed: VoiceSettings =
            serde_json::from_str(r#"{"shortcut":"Alt+F8","onOpen":false}"#).unwrap();
        assert_eq!(changed.shortcut, "Alt+F8");
        assert!(!changed.on_open && changed.while_working && changed.speaks);

        let quiet: VoiceSettings = serde_json::from_str(r#"{"speaks":false}"#).unwrap();
        assert!(!quiet.speaks);
    }

    #[test]
    fn sky_dev_does_not_take_its_own_voice_for_a_request() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        // It spoke from the first second to the third.
        let spoke = Inner {
            spoke: VecDeque::from([Spoke {
                from: at(1000),
                until: Some(at(3000)),
            }]),
            ..Inner::default()
        };
        for (from, until, own) in [
            // Said and done before it spoke.
            (0, 900, false),
            // The user was still talking when it began.
            (500, 1100, true),
            (1500, 2500, true),
            // Its last word, still on the way through the room.
            (2900, 3300, true),
            (3500, 4200, true),
            // Quiet again.
            (3700, 4500, false),
            (5000, 6000, false),
        ] {
            assert_eq!(
                spoke.heard_itself(at(from), at(until)),
                own,
                "{from} to {until}"
            );
        }

        // The talk key goes down. The microphone has been hearing someone since
        // it spoke, or hears nobody.
        for (hearing, pressed, mixed) in [
            (Some(1200), 2000, true),
            (Some(1200), 9000, true),
            (Some(3300), 3900, true),
            (Some(3900), 4500, false),
            (None, 2000, true),
            (None, 3300, true),
            (None, 3900, false),
        ] {
            let inner = Inner {
                hearing: hearing.map(at),
                spoke: spoke.spoke.clone(),
                ..Inner::default()
            };
            assert_eq!(
                inner.is_mixed_with_its_own(at(pressed)),
                mixed,
                "{hearing:?} {pressed}"
            );
        }

        // While it speaks, everything since it began is its own.
        let speaking = Inner {
            spoke: VecDeque::from([
                Spoke {
                    from: at(1000),
                    until: Some(at(3000)),
                },
                Spoke {
                    from: at(8000),
                    until: None,
                },
            ]),
            ..Inner::default()
        };
        assert!(speaking.heard_itself(at(8500), at(60_000)));
        assert!(!speaking.heard_itself(at(5000), at(6000)));
        // What it said before that is not forgotten: sound from then may
        // still be waiting to be looked at.
        assert!(speaking.heard_itself(at(1500), at(2500)));
        // And nothing is its own, if it never spoke.
        assert!(!Inner::default().heard_itself(at(0), at(9000)));
    }

    #[test]
    fn it_remembers_only_the_last_few_things_it_said() {
        let mut inner = Inner::default();
        for _ in 0..SPOKE_KEPT + 3 {
            inner.began_speaking();
            inner.ended_speaking();
        }
        assert_eq!(inner.spoke.len(), SPOKE_KEPT);
        assert!(inner.spoke.iter().all(|spoke| spoke.until.is_some()));
        // The end of one is not moved by ending it again.
        let ended = inner.spoke.back().and_then(|spoke| spoke.until);
        inner.ended_speaking();
        assert_eq!(inner.spoke.back().and_then(|spoke| spoke.until), ended);
    }

    #[test]
    fn hushing_ends_what_is_being_said() {
        let cancel = CancellationToken::new();
        let mut inner = Inner {
            speaking: Some(Speaking {
                id: 1,
                cancel: cancel.clone(),
            }),
            ..Inner::default()
        };
        inner.began_speaking();
        inner.hush();
        assert!(cancel.is_cancelled());
        assert!(inner.speaking.is_none());
        // From now on its voice fades from the room.
        assert!(
            inner
                .spoke
                .back()
                .is_some_and(|spoke| spoke.until.is_some())
        );
        // Nothing to end is no trouble either.
        Inner::default().hush();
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
            hearing: Some(Instant::now()),
            turn: 7,
            ..Inner::default()
        };
        inner.refuse(problem(), true);
        assert!(!inner.wanted());
        assert!(!inner.by_user && !inner.for_task && !inner.key_speech);
        assert!(!inner.opening && inner.hearing.is_none() && !inner.asked);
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
            speaking: true,
            heard: Some("Hello".to_owned()),
            note: None,
            problem: Some(Problem::no_model()),
        };
        assert_eq!(
            serde_json::to_value(view).unwrap(),
            serde_json::json!({
                "state": "understanding",
                "held": true,
                "speaking": true,
                "heard": "Hello",
                "note": null,
                "problem": {
                    "text": "To talk to Sky-Dev, open Settings, then Models. Download a speech model there, or choose a Transcriber.",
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
