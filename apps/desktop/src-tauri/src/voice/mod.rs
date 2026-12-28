//! Talking with the user: waking up and going to sleep, the microphone, the talk key,
//! what spoken words do, and what Sky-Dev says aloud.
//!
//! While Sky-Dev is asleep, only its name is listened for, on this computer, and nothing
//! of what is heard leaves it. While it is awake, what is said goes to the Transcriber
//! the user chose. If that is this computer, it does not leave at all. While nobody can
//! be in front of the screen, nothing is listened to. Nothing that was said is logged.

mod ahead;
pub mod allow;
pub mod commands;
pub mod left_out;
mod names;
pub mod owner;
mod shortcut;
mod speak;
mod wake;
mod words;

use std::{
    collections::VecDeque,
    fmt, mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sky_core::Language;
use sky_platform::{Access, Permission, Point};
use sky_providers::{CancellationToken, Client, ProviderError, ProviderId, Timing, Usage};
use sky_voice::{
    Attention, Earlier, Echo, Heard, Microphone, Pace, Utterance, VoiceError, choose_microphone,
};
use sky_wake::Voiceprint;
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    sync::{mpsc, oneshot},
    time::{sleep, timeout},
};

use crate::{
    agent::{self, Situation, Told},
    models::{self, Listener, Models, ModelsError, blocking},
    orb, panel,
    platform::System,
    preferences::Preferences,
    settings_window, startup,
};
use ahead::Ahead;
use left_out::LeftOut;
use owner::Who;
use wake::Ear;
use words::{Action, Now, Why};

pub use owner::LEVEL_EVENT as LEVEL_IN_SETTINGS;
pub use shortcut::{resume as resume_shortcut, start, suspend as suspend_shortcut};
pub use speak::{Line, player, say, time_to_hear};
pub use words::{DO_IT, is_surely_work, mode_for};

const SETTING: &str = "voice";
/// Tells the pages whether Sky-Dev listens, and what was said.
const EVENT: &str = "voice";
/// Tells the agent how loud the user is, many times a second.
const LEVEL_EVENT: &str = "voice-level";
/// How speech-to-text and speaking show up in the list of usage.
const TASK: &str = "Voice";
/// What Sky-Dev is called until the user gives it another name.
const NAME: &str = "Sky-Dev";
/// It goes to sleep by itself after this long without anybody saying or doing anything.
const QUIET: Duration = Duration::from_secs(30);
/// How long it takes to read a letter. The page gives its captions the same time.
const TO_READ: Duration = Duration::from_millis(60);
/// More speech than this in a minute is a room full of sound, and no conversation.
const MOST_A_MINUTE: usize = 20;
const MINUTE: Duration = Duration::from_secs(60);
/// How long the system's own question about the microphone may stay open.
const TIME_TO_ALLOW: Duration = Duration::from_secs(60);
const LOOK_AGAIN: Duration = Duration::from_millis(300);
/// A word for a running task is understood quickly, or it is too late.
const TIME_FOR_A_COMMAND: Duration = Duration::from_secs(15);
/// How often the things that depend on time are looked at, and how often the displays.
const TICK: Duration = Duration::from_secs(1);
const TICKS_TO_LOOK_AFTER: u32 = 5;
/// If the microphone fails while it only waits for the name, nobody is there to press
/// anything. It is tried again after this long.
const TRY_AGAIN: Duration = Duration::from_secs(30);
/// What begins this soon after the name was said is for Sky-Dev.
const CALLED_FOR: Duration = Duration::from_secs(8);
/// The name ends what Sky-Dev is saying within this time.
const TO_FALL_SILENT: Duration = Duration::from_millis(500);
/// After listening could not begin, it is tried again after this long, and after twice as
/// long every time.
const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
/// If this computer takes longer than this for a sentence, there is a quicker way.
const SLOW: Duration = Duration::from_secs(3);
/// Whoever says hello again so soon gets no answer.
const GREETED: Duration = Duration::from_secs(60);
/// The setting that says that the user has been told about it.
const TOLD_IT_IS_SLOW: &str = "told-speech-is-slow";
/// Whoever has only said the name to cut it short is not heard for longer than this after
/// that. What the microphone took in was its own voice.
const ONLY_THE_NAME: Duration = Duration::from_millis(300);
/// How long after the talk key came up its words may still arrive.
const KEY_GRACE: Duration = Duration::from_secs(3);
/// Fingers leave the keys of a shortcut one after the other. Sky-Dev presses
/// none of its own until this long after the talk key came up.
const LET_GO: Duration = Duration::from_millis(150);
/// Someone who keeps the talk key down is saying the next thing.
const TIME_TO_LET_GO: Duration = Duration::from_secs(30);
const KEY_LOOK_AGAIN: Duration = Duration::from_millis(20);
/// Nobody says anything in less. Pressing the talk key only for a moment opens the line
/// to type in.
const TAP: Duration = Duration::from_millis(300);
/// Fewer words than this say nothing about who has said them.
const A_SENTENCE: usize = 3;
/// How many of the last things Sky-Dev said it remembers the time of. What
/// was heard meanwhile may still be waiting to be looked at.
const SPOKE_KEPT: usize = 8;

/// How the user wants to talk to Sky-Dev.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceSettings {
    /// Held down to talk.
    pub shortcut: String,
    /// What the user calls Sky-Dev. Empty until they have given it a name.
    pub name: String,
    /// It wakes up when it hears its name.
    pub hears_name: bool,
    /// How easily it does.
    pub ear: Ear,
    /// Go on listening during a task, also without the name.
    pub while_working: bool,
    /// Say answers aloud to someone who asked aloud.
    pub speaks: bool,
    /// Listen to the user while it speaks, and stop when they do.
    pub talks_over: bool,
    /// It stays in its corner while it sleeps.
    pub shows_asleep: bool,
    /// Only the voice of the user counts, once it knows that.
    pub only_me: bool,
    /// The voice of ElevenLabs that speaks. `None` for the one of the computer.
    pub voice: Option<ChosenVoice>,
    /// Version 0.9 had a switch for listening as soon as it opens. This is only read, and
    /// never written: whoever had turned that off is asked before it listens again.
    #[serde(rename = "onOpen", skip_serializing)]
    pub listened_on_open: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChosenVoice {
    pub id: String,
    pub name: String,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            shortcut: "Ctrl+Space".to_owned(),
            name: String::new(),
            // Until there is a name. Saving the first one turns it on.
            hears_name: false,
            ear: Ear::default(),
            while_working: true,
            speaks: true,
            talks_over: false,
            shows_asleep: true,
            only_me: false,
            voice: None,
            listened_on_open: None,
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

/// What the agent and its card show about talking.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    /// The agent is open.
    awake: bool,
    state: State,
    /// Asleep, it can hear its name right now.
    hears_name: bool,
    /// The talk key is down.
    held: bool,
    /// Sky-Dev is saying something aloud.
    speaking: bool,
    /// It works out what to answer.
    thinking: bool,
    /// The computer is locked, so nobody can read anything.
    locked: bool,
    /// What the user said last.
    heard: Option<String>,
    /// What Sky-Dev answers, also if nobody hears it.
    said: Option<String>,
    /// A hint about listening.
    note: Option<String>,
    problem: Option<Problem>,
}

/// What someone said does not belong in a log.
impl fmt::Debug for VoiceView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VoiceView")
            .field("awake", &self.awake)
            .field("state", &self.state)
            .field("held", &self.held)
            .field("speaking", &self.speaking)
            .field("thinking", &self.thinking)
            .field("locked", &self.locked)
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

/// What the card offers to do about a problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Help {
    /// Trying again is all there is.
    Retry,
    /// The user has not said yet that Sky-Dev may listen.
    Agree,
    /// Something has to be fixed in the settings, under Providers & models.
    Settings,
    /// The same, under Voice.
    Voice,
    /// The same, under Name & voice.
    Name,
    /// The system keeps the microphone from Sky-Dev.
    Microphone,
}

impl Help {
    /// Whether trying once more could help. Everything else has to be changed first.
    const fn is_a_try(self) -> bool {
        matches!(self, Self::Retry | Self::Microphone)
    }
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

    /// A key, an address or a speech model is missing.
    fn nobody_listens(error: &ModelsError) -> Self {
        let help = if matches!(error, ModelsError::Told(_)) {
            Help::Voice
        } else {
            Help::Retry
        };
        Self::new(error.to_string(), help)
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
            // Its key is under Name & voice, and everybody else's is under Providers & models.
            (Listener::Provider { choice, .. }, _) if choice.provider == ProviderId::ElevenLabs => {
                Help::Name
            }
            _ => Help::Settings,
        };
        Self::new(listener.explain(error), help)
    }

    /// For the log, where the name of a microphone does not belong.
    const fn kind(&self) -> &'static str {
        match self.help {
            Help::Retry => "failed",
            Help::Agree => "not agreed to",
            Help::Settings | Help::Voice | Help::Name => "not set up",
            Help::Microphone => "not allowed by the system",
        }
    }
}

/// How somebody has woken it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Woken {
    ByName,
    /// With the talk key, which they are holding down.
    ByKey,
    /// With a click, or by opening the app.
    ByHand,
    /// A task has a question.
    ForAQuestion,
}

/// Whether Sky-Dev is awake and listens, and why.
#[derive(Default)]
pub struct Voice {
    inner: Mutex<Inner>,
    /// What it plays itself, for the microphone to leave out.
    echo: Echo,
}

#[derive(Default)]
struct Inner {
    settings: VoiceSettings,
    /// The one language for everything that is said.
    language: Language,
    /// Why the talk key does not work, if it does not.
    shortcut_problem: Option<String>,

    /// The agent is open.
    awake: bool,
    /// It is only open for somebody who types or reads, and has not heard anything for a
    /// while. So it listens for its name only.
    rests: bool,
    /// The computer is locked. Whoever speaks now may not use it.
    is_locked: bool,
    /// The displays are off. An open microphone would keep the computer from going to sleep.
    is_dark: bool,
    /// A task runs.
    at_work: bool,
    /// It has asked the user something: the number of the question, and since when.
    asked: Option<(u64, Instant)>,
    /// When its name was said. What comes right after that is for Sky-Dev.
    called: Option<Instant>,
    /// When it has last said hello.
    greeted: Option<Instant>,
    /// The settings wait for somebody to say the name. That wakes nobody.
    trial: Option<oneshot::Sender<()>>,
    /// They wait for somebody to read a sentence, to learn how they sound.
    teacher: Option<oneshot::Sender<Utterance>>,
    /// How the user sounds, if they have taught it that.
    owner: Option<Voiceprint>,
    /// Whoever talks with it right now.
    focus: Option<owner::Focus>,
    /// When somebody last said, heard or did something.
    last_sign: Option<Instant>,
    /// When that was, before the one who speaks now began.
    sign_before: Option<Instant>,

    key_down: bool,
    /// What was said with the talk key down is still on its way.
    key_speech: bool,
    key_released: Option<Instant>,
    key_pressed: Option<Instant>,
    /// There was something on the screen to clear when the talk key went down.
    /// The key itself may have taken it away.
    saw_marks: bool,

    /// Listening did not work. The next try waits for the user.
    refused: bool,
    /// Listening for the name did not work, since then and for this reason.
    name_failed: Option<Instant>,
    name_problem: Option<String>,

    open: Option<Open>,
    opening: bool,
    /// How often in a row it could not be opened, and when that was last.
    failures: u32,
    failed: Option<Instant>,
    /// Goes up whenever the microphone opens or closes. What belongs to an
    /// earlier turn is dropped.
    turn: u64,
    /// Since when someone has been speaking.
    hearing: Option<Instant>,
    /// Utterances that are being turned into text.
    pending: u32,

    /// Ends what is being thought about.
    thinking: Option<CancellationToken>,
    /// What is being said aloud.
    speaking: Option<Speaking>,
    /// When the user has cut that short, if nothing else was said since.
    cut_short: Option<Instant>,
    /// How many things were said aloud. The end of an earlier one must not
    /// be taken for the end of a later one.
    said: u64,
    /// When Sky-Dev spoke lately, the latest last.
    spoke: VecDeque<Spoke>,
    /// What it said last, in small letters and without marks, with a space before each
    /// word.
    own_words: String,
    /// Which of its words the microphone has found meanwhile.
    own_found: Vec<String>,

    view: VoiceView,
    /// What the pages were told last.
    shown: VoiceView,
}

struct Open {
    microphone: Microphone,
    /// Ends what is being turned into text.
    cancel: CancellationToken,
    /// For whoever turns speech into text.
    queue: mpsc::UnboundedSender<Work>,
    /// The words that it can find by itself. The first ones are the name, and the others
    /// end what Sky-Dev is saying.
    words: Vec<String>,
    names: usize,
    /// What it was told last.
    attention: Attention,
    pace: Pace,
    /// The one who turns speech into text knows that there will be some.
    is_ready: bool,
    /// Who can do that while somebody is still speaking, once it is known.
    live: Option<Arc<Client>>,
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
    /// How long its voice is still in the room after the last word, and on its way
    /// through the loudspeaker and the microphone.
    echo: Duration,
    /// The microphone leaves this voice out of what it hears.
    is_left_out: bool,
}

impl Spoke {
    fn is_over(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now >= until + self.echo)
    }
}

/// Something for the one who turns speech into text.
enum Work {
    /// There will be something to understand soon.
    GetReady,
    Understand(Said),
}

/// After so long, whoever has said something has said it again.
const TOO_LATE: Duration = Duration::from_secs(4);

/// Something the microphone took for speech, and when.
struct Said {
    utterance: Utterance,
    /// When the microphone noticed the beginning of it.
    began: Instant,
    /// When it had been quiet for long enough to be sure of the end.
    ended: Instant,
    /// Its name was said just before.
    called: bool,
    /// Where the pointer was then, for someone who says "click here".
    pointer: Option<Point>,
    /// It is on its way to whoever turns it into text already.
    ahead: Option<Ahead>,
}

impl Said {
    /// Whether nobody waits for this any more. What is surely meant for Sky-Dev is never
    /// too late.
    fn is_too_late(&self) -> bool {
        let is_theirs = self.called || self.utterance.was_held();
        !is_theirs && self.ended.elapsed() > TOO_LATE
    }

    /// The quiet that showed it was over is not part of it.
    fn last_sound(&self) -> Instant {
        self.ended
            .checked_sub(self.utterance.pause())
            .unwrap_or(self.ended)
    }
}

/// What came of something that was said.
enum Outcome {
    /// It was done, or there was nothing to do.
    Done,
    /// The user should see what Sky-Dev made of it. `aloud` if it is an
    /// answer to something they asked for, and not a hint about listening.
    Told { note: String, aloud: bool },
    /// Listening cannot go on.
    Failed(Problem),
}

impl Voice {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Inner {
    /// What the microphone has to be open for: everything that is said, or only the
    /// name. `None` if nobody needs it.
    fn wants(&self) -> Option<Attention> {
        if self.is_locked || self.is_dark && !self.awake {
            return None;
        }
        if self.teacher.is_some() {
            // If that has failed, the settings say why, and nobody tries once more.
            return (!self.refused).then_some(Attention::All);
        }
        // Whoever is called, or has asked something, listens.
        let expects = self.asked.is_some() || self.called.is_some();
        let hears = !self.at_work || self.settings.while_working || expects;
        let talks = self.awake && !self.rests && hears;
        if !self.refused && (talks || self.key_down || self.key_speech) {
            return Some(Attention::All);
        }
        let waits = !self.awake || self.rests || self.at_work;
        (waits && self.can_hear_name()).then_some(Attention::Name)
    }

    /// Whether listening may begin now. After a failure it waits, and longer every time, so
    /// that no mistake can make it try without end.
    fn may_open(&self, now: Instant) -> bool {
        let pause = FIRST_PAUSE
            .saturating_mul(2_u32.saturating_pow(self.failures.saturating_sub(1)))
            .min(LONGEST_PAUSE);
        self.failed
            .is_none_or(|failed| now.saturating_duration_since(failed) >= pause)
    }

    fn has_not_opened(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        self.failed = Some(now);
    }

    /// Somebody wants it to listen, so it is tried at once.
    fn may_try_again(&mut self) {
        self.refused = false;
        self.view.problem = None;
        self.failures = 0;
        self.failed = None;
    }

    /// Whether a hello gets an answer now.
    fn greets(&mut self, now: Instant) -> bool {
        let is_soon = |last| now.saturating_duration_since(last) < GREETED;
        if self.greeted.is_some_and(is_soon) {
            return false;
        }
        self.greeted = Some(now);
        true
    }

    fn can_hear_name(&self) -> bool {
        // Trying it out needs no switch.
        let is_wanted = self.settings.hears_name || self.trial.is_some();
        is_wanted && !self.settings.name.is_empty() && self.name_failed.is_none()
    }

    /// The same at this moment: while Sky-Dev speaks, it would hear itself. And "stop" has
    /// to work then, also if it only waits for its name otherwise.
    fn attention(&self, now: Instant) -> Option<Attention> {
        let wants = self.wants()?;
        let Some(spoke) = self.spoke.back().filter(|spoke| !spoke.is_over(now)) else {
            return Some(wants);
        };
        // Its name cuts short what it is saying, and whoever has said that is listened to
        // from there on.
        let was_called = self.called.zip(spoke.until);
        let was_called = was_called.is_some_and(|(called, until)| until <= called + TO_FALL_SILENT);
        let hears = was_called || wants == Attention::All && self.hears_over(spoke);
        Some(if hears { wants } else { Attention::Over })
    }

    fn hears_over(&self, spoke: &Spoke) -> bool {
        self.settings.talks_over && spoke.is_left_out
    }

    /// Opens or closes the microphone to match what is wanted, and tells the pages.
    fn settle(&mut self, app: &AppHandle) {
        let now = Instant::now();
        let attention = self.attention(now);
        // Otherwise it is looked at again with the next tick.
        let may_open = self.open.is_none() && !self.opening && self.may_open(now);
        if attention.is_some() && may_open {
            self.opening = true;
            self.turn += 1;
            tauri::async_runtime::spawn(open(app.clone(), self.turn));
        } else if attention.is_none() && (self.open.is_some() || self.opening) {
            self.close();
        }
        // During a task only a word or two is expected.
        let pace = if self.at_work && self.asked.is_none() && self.called.is_none() {
            Pace::Word
        } else {
            Pace::Sentence
        };
        if let (Some(open), Some(attention)) = (&mut self.open, attention) {
            if open.attention != attention {
                let anew = match open.attention {
                    // What was said while it slept was said to somebody else, and what was
                    // said while it spoke is its own voice, or nobody was to talk over it.
                    Attention::Name | Attention::Over => true,
                    Attention::All => false,
                };
                open.microphone.attend(attention, anew);
                open.attention = attention;
            }
            if open.pace != pace {
                open.microphone.set_pace(pace);
                open.pace = pace;
            }
            if attention == Attention::All && !mem::replace(&mut open.is_ready, true) {
                // The other end is gone once listening has stopped.
                let _ = open.queue.send(Work::GetReady);
            }
        }
        // Once its voice has faded, it listens again.
        if attention == Some(Attention::Over)
            && let Some(Spoke {
                until: Some(until),
                echo,
                ..
            }) = self.spoke.back().copied()
        {
            let rest = (until + echo).saturating_duration_since(now);
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                sleep(rest).await;
                change(&app, |_| {});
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
        self.key_speech = false;
    }

    /// Ends what is being said aloud, in the middle of a word. Returns whether there
    /// was anything.
    fn hush(&mut self) -> bool {
        let speaking = self.speaking.take();
        if let Some(speaking) = &speaking {
            speaking.cancel.cancel();
            self.ended_speaking();
            self.cut_short = Some(Instant::now());
        }
        speaking.is_some()
    }

    fn stop_thinking(&mut self) {
        if let Some(thinking) = self.thinking.take() {
            thinking.cancel();
        }
    }

    /// The first sound of a sentence comes out of the loudspeaker.
    fn began_speaking(&mut self, echo: Duration, is_left_out: bool, text: &str) {
        let last = self.spoke.back_mut();
        if let Some(last) = last.filter(|spoke| spoke.until.is_none()) {
            last.is_left_out &= is_left_out;
            last.echo = last.echo.max(echo);
        } else {
            self.cut_short = None;
            self.own_words.clear();
            self.own_found.clear();
            self.spoke.push_back(Spoke {
                from: Instant::now(),
                until: None,
                echo,
                is_left_out,
            });
            if self.spoke.len() > SPOKE_KEPT {
                self.spoke.pop_front();
            }
        }
        self.own_words.push(' ');
        self.own_words.push_str(&only_words(text));
    }

    /// Whether a word that the microphone has found is one that Sky-Dev says itself. A
    /// little of its voice is always left, also if the microphone leaves it out. It can
    /// only be found as often as it is said: after that, somebody else has said it.
    fn says_itself(&mut self, word: &str, now: Instant) -> bool {
        if self.spoke.back().is_none_or(|spoke| spoke.is_over(now)) {
            return false;
        }
        // "Christopher" has no "stop" in it, but "stopped" and "nonstop" do.
        let word = only_words(word);
        let begins = self.own_words.matches(&format!(" {word}")).count();
        let ends = |said: &&str| said.ends_with(&word) && !said.starts_with(&word);
        let is_said = begins + self.own_words.split(' ').filter(ends).count();
        let was_found = self.own_found.iter().filter(|found| **found == word);
        let is_own = was_found.count() < is_said;
        self.own_found.push(word);
        is_own
    }

    /// Whether this is its own sentence, which somebody was allowed to talk over. It was
    /// heard from `from` until `until`.
    fn has_said(&self, text: &str, from: Instant, until: Instant) -> bool {
        let is_its_voice = self.spoke.back().is_some_and(|spoke| {
            // Its voice is gone soon after it has fallen silent. Whoever goes on is
            // somebody else, who may have picked one of the choices that it has read out.
            let goes_on = |silent| until >= silent + ONLY_THE_NAME;
            !spoke.is_over(from) && !spoke.until.is_some_and(goes_on)
        });
        let words = only_words(text);
        // Whoever answers "yes" may well use one of its words.
        is_its_voice && words.split(' ').count() >= A_SENTENCE && self.own_words.contains(&words)
    }

    /// Its name has cut it short, and by `until` nobody had said anything else. What the
    /// microphone heard is how it fell silent.
    fn was_only_called(&self, until: Instant) -> bool {
        self.spoke.back().is_some_and(|spoke| {
            let silent = spoke.until;
            !spoke.is_left_out && silent.is_some_and(|silent| until < silent + ONLY_THE_NAME)
        })
    }

    fn ended_speaking(&mut self) {
        if let Some(spoke) = self.spoke.back_mut() {
            spoke.until.get_or_insert_with(Instant::now);
        }
        self.has_happened();
    }

    /// Whether its voice comes out of the loudspeaker right now.
    fn is_audible(&self) -> bool {
        self.spoke.back().is_some_and(|spoke| spoke.until.is_none())
    }

    /// Whether the microphone took in sound, from `from` until `until`,
    /// while Sky-Dev spoke or while its voice was still in the room. That is
    /// its own voice, or someone talking over it, and neither is a request.
    fn heard_itself(&self, from: Instant, until: Instant) -> bool {
        self.spoke.iter().any(|spoke| {
            let quiet_again = spoke.until.map(|until| until + spoke.echo);
            !self.hears_over(spoke)
                && until > spoke.from
                && quiet_again.is_none_or(|quiet| from < quiet)
        })
    }

    /// Whether Sky-Dev's own voice is in what the microphone has heard of the
    /// one who is speaking now, or would get into what is said next.
    fn is_mixed_with_its_own(&self, now: Instant) -> bool {
        self.heard_itself(self.hearing.unwrap_or(now), now)
    }

    /// What becomes of what was heard before the talk key went down. What Sky-Dev was saying
    /// is not what the user says. Nor is what was said to somebody else while it slept, or
    /// while it worked and had asked nothing. But whoever presses the key a moment too late
    /// has only just begun.
    fn earlier(&self, now: Instant) -> Earlier {
        let slept = |open: &Open| open.attention == Attention::Name;
        let has_gone_on = |since| now.saturating_duration_since(since) > TAP;
        let is_for_others = self.at_work
            && self.asked.is_none()
            && self.called.is_none()
            && self.hearing.is_some_and(has_gone_on);
        if self.is_mixed_with_its_own(now) || self.open.as_ref().is_some_and(slept) {
            Earlier::IsLeftOut
        } else if is_for_others {
            Earlier::IsApart
        } else {
            Earlier::Counts
        }
    }

    /// Somebody said, heard or did something, so it stays awake.
    fn has_happened(&mut self) {
        // They may still be reading.
        self.last_sign = self.last_sign.max(Some(Instant::now()));
        self.rests = false;
    }

    /// There is something new to read. That takes a while, and nobody says anything
    /// meanwhile.
    fn has_shown(&mut self, letters: usize) {
        let letters = u32::try_from(letters).unwrap_or(u32::MAX);
        let read = Instant::now().checked_add(TO_READ.saturating_mul(letters));
        self.has_happened();
        self.last_sign = self.last_sign.max(read);
    }

    /// Whether nobody has said or done anything for so long that it can go to sleep.
    fn is_quiet(&self, now: Instant) -> bool {
        let is_busy = self.at_work
            || self.asked.is_some()
            || self.key_down
            || self.hearing.is_some()
            || self.pending > 0
            || self.thinking.is_some()
            || self.speaking.is_some();
        let has_been = self
            .last_sign
            .is_none_or(|last| now.saturating_duration_since(last) >= QUIET);
        self.awake && !is_busy && has_been
    }

    /// The agent opens. Returns whether it was open already.
    fn opens(&mut self) -> bool {
        let was_awake = mem::replace(&mut self.awake, true);
        self.may_try_again();
        if !was_awake {
            self.forget();
        }
        self.has_happened();
        was_awake
    }

    /// Nothing of what was said before is shown any more, so nobody needs the time to read
    /// it.
    fn forget(&mut self) {
        self.view.heard = None;
        self.view.said = None;
        self.view.note = None;
        self.view.problem = None;
        self.last_sign = None;
    }

    /// Shows what they have said or typed. What was there to read makes room for it.
    fn shows_request(&mut self, text: &str) {
        self.view.heard = Some(text.to_owned());
        self.view.said = None;
        self.view.note = None;
        self.last_sign = None;
        self.has_happened();
    }

    /// Gives up listening until the user does something about it.
    fn refuse(&mut self, problem: Problem) {
        self.refused = true;
        self.close();
        self.view.problem = Some(problem);
    }

    fn publish(&mut self, app: &AppHandle) {
        let listens_to_all = self
            .open
            .as_ref()
            .is_some_and(|open| open.attention != Attention::Name);
        self.view.state = if self.open.is_none() && self.opening && self.awake {
            State::Starting
        } else if !listens_to_all {
            State::Off
        } else if self.hearing.is_some() {
            State::Hearing
        } else if self.pending > 0 {
            State::Understanding
        } else {
            State::Listening
        };
        self.view.awake = self.awake;
        self.view.hears_name = self.open.is_some() && self.can_hear_name();
        self.view.held = self.key_down && self.open.is_some();
        self.view.speaking = self.speaking.is_some() && self.is_audible();
        self.view.thinking = self.thinking.is_some();
        self.view.locked = self.is_locked;
        if self.view == self.shown {
            return;
        }
        self.shown = self.view.clone();
        for label in [orb::LABEL, panel::LABEL] {
            if let Err(error) = app.emit_to(label, EVENT, &self.view) {
                tracing::error!(%error, label, "could not tell a page about listening");
            }
        }
    }
}

/// The words of a text in small letters, with a space between them.
fn only_words(text: &str) -> String {
    let text = text.to_lowercase();
    let is_between = |letter: char| {
        letter.is_whitespace()
            || letter.is_ascii_punctuation()
            || matches!(letter, '’' | '‘' | '“' | '”' | '…' | '–' | '—' | '।')
    };
    let words = text.split(is_between).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

fn with<T>(app: &AppHandle, read: impl FnOnce(&mut Inner) -> T) -> T {
    let voice = app.state::<Voice>();
    let mut inner = voice.lock();
    read(&mut inner)
}

/// Changes something, and does what follows from that.
fn change<T>(app: &AppHandle, change: impl FnOnce(&mut Inner) -> T) -> T {
    with(app, |inner| {
        let changed = change(inner);
        inner.settle(app);
        changed
    })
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

/// What the user calls it. Empty until they have given it a name.
fn name(app: &AppHandle) -> String {
    with(app, |inner| inner.settings.name.clone())
}

/// The name by itself: "Jarvis" for "Hey Jarvis". Without one, the name that it came with.
pub fn short_name(app: &AppHandle) -> String {
    let name = name(app);
    match names::without_greeting(&name) {
        Some(short) => short.to_owned(),
        None if name.is_empty() => NAME.to_owned(),
        None => name,
    }
}

/// The language in which it hears, thinks and speaks.
pub fn language(app: &AppHandle) -> Language {
    with(app, |inner| inner.language)
}

/// Whether the agent is open, and whether it can be seen while it is not.
pub fn is_seen(app: &AppHandle) -> (bool, bool) {
    with(app, |inner| (inner.awake, inner.settings.shows_asleep))
}

/// Whether it is awake, cannot listen, and may be able to if it tries once more.
pub fn has_problem(app: &AppHandle) -> bool {
    with(app, |inner| {
        let problem = inner.view.problem.as_ref();
        inner.awake && problem.is_some_and(|problem| problem.help.is_a_try())
    })
}

/// Whose voice gets the text of what Sky-Dev says aloud. `None` if that is the computer's
/// own, or if it says nothing.
pub fn speaks_with(app: &AppHandle) -> Option<&'static str> {
    let is_elsewhere = with(app, |inner| {
        inner.settings.speaks && inner.settings.voice.is_some()
    });
    is_elsewhere.then(|| ProviderId::ElevenLabs.name())
}

/// The user types into the card, or moves the pointer over it.
pub fn uses_the_card(app: &AppHandle) {
    change(app, Inner::has_happened);
}

/// Looks after everything that depends on time, for as long as the app runs.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut ticks = 0_u32;
        loop {
            sleep(TICK).await;
            look_whether_somebody_is_there(&app).await;
            let goes_to_sleep = change(&app, |inner| {
                let now = Instant::now();
                let is_past = |at: Option<Instant>, time| at.is_some_and(|at| at.elapsed() >= time);
                if inner.hearing.is_none() && is_past(inner.called, CALLED_FOR) {
                    inner.called = None;
                }
                let is_heard = inner.key_down || inner.hearing.is_some() || inner.pending > 0;
                if !is_heard && is_past(inner.key_released, KEY_GRACE) {
                    inner.key_speech = false;
                }
                if is_past(inner.name_failed, TRY_AGAIN) {
                    inner.name_failed = None;
                }
                inner.is_quiet(now)
            });
            if goes_to_sleep {
                // Whoever types or has to allow something takes their time. But what is
                // said meanwhile is not for Sky-Dev.
                if panel::waits_for_them(&app).await {
                    change(&app, |inner| inner.rests = inner.is_quiet(Instant::now()));
                } else {
                    fall_asleep(&app, "nobody said anything for a while");
                }
            }
            ticks = ticks.wrapping_add(1);
            if ticks.is_multiple_of(TICKS_TO_LOOK_AFTER) {
                orb::look_after(&app);
            }
        }
    });
}

/// Nobody is to use a locked computer by talking to it, or to hear what it reads out.
async fn look_whether_somebody_is_there(app: &AppHandle) {
    let looked = System::run(app, |platform| {
        let presence = &platform.presence;
        Ok((presence.is_locked(), presence.is_dark()))
    });
    let (is_locked, is_dark) = looked.await.unwrap_or_default();
    let was_locked = change(app, |inner| {
        inner.is_dark = is_dark;
        if is_locked {
            // Also what a task has to say, which goes on while the agent is closed.
            inner.hush();
        }
        mem::replace(&mut inner.is_locked, is_locked)
    });
    if is_locked && !was_locked {
        fall_asleep(app, "the computer is locked");
    }
}

/// Opens the agent, which then listens to everything that is said. It may be open
/// already.
pub fn wake(app: &AppHandle, how: Woken) {
    // Before that, it knows neither what the user has set nor how they sound.
    if !startup::is_ready_to_open() {
        return;
    }
    if !change(app, Inner::opens) {
        has_woken(app, how);
    }
}

fn has_woken(app: &AppHandle, how: Woken) {
    tracing::info!(?how, "awake");
    if how != Woken::ByKey {
        speak::chime(app, true);
    }
    orb::settle(app);
}

/// Closes the agent. It goes back to its corner and listens for its name only.
pub fn go_to_sleep(app: &AppHandle) {
    fall_asleep(app, "the user wanted it");
}

fn fall_asleep(app: &AppHandle, why: &str) {
    let was_awake = change(app, |inner| {
        let was_awake = mem::replace(&mut inner.awake, false);
        if was_awake {
            inner.called = None;
            inner.focus = None;
            inner.refused = false;
            inner.hush();
            inner.stop_thinking();
            inner.forget();
            // The next time, nothing from now counts.
            inner.close();
        }
        was_awake
    });
    agent::nothing_is_written();
    if was_awake {
        tracing::info!(why, "asleep");
        speak::chime(app, false);
        orb::settle(app);
    }
}

/// A task begins. `goes_on` says that Sky-Dev is just saying what it is about to do.
pub fn task_started(app: &AppHandle, goes_on: bool) {
    change(app, |inner| {
        inner.awake = true;
        inner.at_work = true;
        inner.may_try_again();
        inner.called = None;
        inner.has_happened();
        if !goes_on {
            // What was being said belongs to what came before.
            inner.hush();
        }
    });
}

pub fn task_ended(app: &AppHandle) {
    change(app, |inner| {
        inner.at_work = false;
        inner.asked = None;
        inner.has_happened();
    });
}

/// The user is asked the question with this number, or nothing any more.
pub fn asks(app: &AppHandle, question: Option<u64>) {
    change(app, |inner| {
        inner.asked = question.map(|question| (question, Instant::now()));
        // How to answer the last one helps nobody any more.
        let language = inner.language;
        inner
            .view
            .note
            .take_if(|note| language.is_how_to_answer(note));
        inner.has_happened();
    });
}

/// Someone else turns speech into text from now on, or in another language. Whoever did
/// it before gets nothing more, not even what is being said at this moment.
pub fn listener_changed(app: &AppHandle) {
    ahead::try_again();
    change(app, |inner| {
        inner.may_try_again();
        // It opens again if it is still wanted.
        if inner.open.is_some() || inner.opening {
            inner.close();
        }
    });
}

/// There is another key for a provider, or none any more.
pub async fn key_changed(app: &AppHandle, provider: ProviderId) {
    if provider == ProviderId::ElevenLabs {
        speak::forget_mouth().await;
    }
    listener_changed(app);
}

/// The user has chosen another language, or the app has just started.
pub fn set_language(app: &AppHandle, language: Language) {
    let is_new = with(app, |inner| {
        mem::replace(&mut inner.language, language) != language
    });
    if is_new {
        listener_changed(app);
    }
}

/// Listens through this microphone from now on. `None` is the one of the system.
pub fn use_microphone(app: &AppHandle, name: Option<String>) {
    static BEFORE: Mutex<Option<String>> = Mutex::new(None);
    let mut before = BEFORE.lock().unwrap_or_else(PoisonError::into_inner);
    if *before == name {
        return;
    }
    before.clone_from(&name);
    choose_microphone(name);
    // If it listens now, it opens again, with the other one.
    if with(app, |inner| inner.open.is_some()) {
        change(app, Inner::close);
    }
}

/// Tries to listen once more.
pub fn listen_again(app: &AppHandle) {
    change(app, |inner| {
        inner.may_try_again();
        inner.name_failed = None;
        inner.has_happened();
    });
}

/// Sleeps, because Doctor needs the microphone or the loudspeaker, or because the user no
/// longer wants to be heard. It may go on listening for its name.
pub fn stop(app: &AppHandle) {
    fall_asleep(app, "something else needs the microphone");
    change(app, |inner| {
        inner.key_speech = false;
        inner.hush();
        // Whether it may still listen for its name shows when it opens again.
        inner.close();
    });
}

/// Returns once nothing is being said aloud.
pub async fn until_quiet(app: &AppHandle) {
    while with(app, |inner| inner.speaking.is_some()) {
        sleep(KEY_LOOK_AGAIN).await;
    }
}

/// Ends what is being said aloud. Returns whether anybody could hear it already.
pub fn hush(app: &AppHandle) -> bool {
    change(app, |inner| {
        let was_audible = inner.is_audible();
        inner.hush() && was_audible
    })
}

/// Sky-Dev works out what to answer, until `None` says that it is done.
pub fn thinks(app: &AppHandle, cancel: Option<CancellationToken>) {
    change(app, |inner| {
        inner.thinking = cancel;
        inner.has_happened();
    });
}

/// Ends what is being thought about.
pub fn stop_thinking(app: &AppHandle) {
    change(app, Inner::stop_thinking);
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
        inner.has_happened();
        if down {
            let now = Instant::now();
            inner.key_pressed = Some(now);
            inner.saw_marks = saw_marks;
            let earlier = inner.earlier(now);
            // Whoever starts to talk does not want to be talked over.
            inner.hush();
            inner.may_try_again();
            inner.key_speech = true;
            if let Some(open) = &inner.open {
                open.microphone.hold(earlier);
            }
        } else {
            inner.key_released = Some(Instant::now());
            was_tapped = inner
                .key_pressed
                .take()
                .is_some_and(|pressed| pressed.elapsed() < TAP);
            if let Some(open) = &inner.open {
                open.microphone.release(!was_tapped);
            }
            // Nobody says anything with a tap. If the key came up before the microphone was
            // open, nothing was heard either.
            if was_tapped || inner.open.is_none() {
                inner.key_speech = false;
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
        wake(app, Woken::ByKey);
    } else if was_tapped {
        panel::show_to_type(app);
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
            Ok((open, name_problem)) => {
                if inner.key_down {
                    open.microphone.hold(Earlier::Counts);
                }
                let can_hear_name = name_problem.is_none();
                inner.name_problem = name_problem;
                if !can_hear_name && inner.wants() == Some(Attention::Name) {
                    // It would listen to nothing.
                    inner.name_failed = Some(Instant::now());
                } else {
                    tracing::info!("listening");
                    (inner.failures, inner.failed) = (0, None);
                    inner.open = Some(open);
                }
            }
            Err(problem) => {
                tracing::info!(reason = problem.kind(), "not listening");
                inner.has_not_opened(Instant::now());
                if inner.wants() == Some(Attention::Name) {
                    inner.name_failed = Some(Instant::now());
                    inner.name_problem = Some(problem.text);
                } else {
                    inner.refuse(problem);
                }
            }
        }
        inner.settle(&app);
    });
}

/// Also returns why it cannot hear its name, if it cannot.
async fn try_open(app: &AppHandle, turn: u64) -> Result<(Open, Option<String>), Problem> {
    let may_listen = blocking(app, |models| {
        let preferences = Preferences::load(models)?;
        Ok(preferences.allowed && preferences.hears)
    });
    match may_listen.await {
        Ok(true) => {}
        Ok(false) => return Err(Problem::not_agreed()),
        Err(error) => return Err(Problem::new(error.to_string(), Help::Retry)),
    }
    let needs_text = with(app, |inner| {
        // Learning a voice is only about how somebody sounds.
        inner.wants() == Some(Attention::All) && inner.teacher.is_none()
    });
    if needs_text {
        // Without anybody who understands speech, there is nothing to open it for.
        let language = language(app);
        let found = blocking(app, move |models| models.listener(language)).await;
        found.map_err(|error| Problem::nobody_listens(&error))?;
    }
    let still_wanted = || with(app, |inner| inner.turn == turn);
    if !system_allows(app, still_wanted).await {
        return Err(Problem::device(&VoiceError::NotAllowed));
    }

    let wake::Ears {
        spotters,
        words,
        names,
        problem,
    } = wake::ears(app).await;
    let echo = app.state::<Voice>().echo.clone();
    let (events, heard) = mpsc::unbounded_channel();
    let microphone = tauri::async_runtime::spawn_blocking(move || {
        Microphone::open(spotters, echo, move |event| {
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
    // One after the other: "pause" and then "continue" must not swap.
    let (queue, work) = mpsc::unbounded_channel();
    tauri::async_runtime::spawn(understand_all(app.clone(), turn, work, cancel.clone()));
    tauri::async_runtime::spawn(hear(app.clone(), turn, heard, queue.clone()));
    let open = Open {
        microphone,
        cancel,
        queue,
        words,
        names,
        attention: Attention::default(),
        pace: Pace::default(),
        is_ready: false,
        live: None,
    };
    Ok((open, problem))
}

/// Follows one open microphone until it closes.
async fn hear(
    app: AppHandle,
    turn: u64,
    mut events: mpsc::UnboundedReceiver<Heard>,
    queue: mpsc::UnboundedSender<Work>,
) {
    let mut began = Instant::now();
    let mut ahead: Option<Ahead> = None;
    // Who has said the word that comes next.
    let mut said_by: Option<(Utterance, bool)> = None;
    while let Some(event) = events.recv().await {
        let going = match event {
            Heard::Level(level) => {
                // The next one comes in a moment.
                let _ = app.emit_to(orb::LABEL, LEVEL_EVENT, level);
                if with(&app, |inner| inner.teacher.is_some()) {
                    let _ = app.emit_to(settings_window::LABEL, owner::LEVEL_EVENT, level);
                }
                true
            }
            Heard::Goes(piece) => {
                if let Some(ahead) = &ahead {
                    ahead.goes(piece);
                }
                true
            }
            Heard::Started => {
                began = Instant::now();
                let live = with(&app, |inner| {
                    let open = inner.open.as_ref().filter(|_| inner.teacher.is_none())?;
                    open.live.clone()
                });
                ahead = live.and_then(|client| Ahead::begin(&app, client, began));
                during(&app, turn, |inner| {
                    inner.hearing = Some(began);
                    inner.sign_before = inner.last_sign;
                    inner.has_happened();
                    inner.view.heard = None;
                    // They talk over it, and it hears them. If it listens for a few words
                    // only, this is itself.
                    let open = inner.open.as_ref();
                    let hears = open.is_some_and(|open| open.attention == Attention::All);
                    if hears && inner.is_audible() {
                        inner.hush();
                    }
                })
            }
            Heard::Dropped => {
                ahead = None;
                during(&app, turn, |inner| {
                    inner.hearing = None;
                    if !inner.key_down {
                        inner.key_speech = false;
                    }
                })
            }
            Heard::By { sound, after_quiet } => {
                said_by = Some((sound, after_quiet));
                true
            }
            Heard::Called(word) => {
                let call = match said_by.take() {
                    // In the middle of a sentence, it has to be as clear as can be.
                    Some((sound, false)) if !wake::is_clearly_called(&app, &sound).await => {
                        Call::ByChance
                    }
                    Some((sound, _)) if !owner::may_have_called(&app, &sound).await => {
                        Call::BySomebodyElse
                    }
                    _ => Call::ForIt,
                };
                was_called(&app, turn, word, call)
            }
            Heard::Spoke(utterance) if with(&app, |inner| inner.teacher.is_some()) => {
                // It is only about how they sound.
                during(&app, turn, |inner| {
                    inner.hearing = None;
                    if let Some(teacher) = inner.teacher.take() {
                        // Nobody may be waiting for it any more.
                        let _ = teacher.send(utterance);
                    }
                })
            }
            Heard::Spoke(utterance) => {
                let ended = Instant::now();
                let pointer = System::run(&app, |platform| platform.input.pointer())
                    .await
                    .ok();
                let mut called = false;
                let going = during(&app, turn, |inner| {
                    inner.hearing = None;
                    inner.pending += 1;
                    inner.has_happened();
                    called = inner
                        .called
                        .take()
                        .is_some_and(|at| began.saturating_duration_since(at) < CALLED_FOR);
                });
                let said = Said {
                    utterance,
                    began,
                    ended,
                    called,
                    pointer,
                    ahead: ahead.take(),
                };
                // The other end is gone once listening has stopped.
                going && queue.send(Work::Understand(said)).is_ok()
            }
            Heard::Failed(error) => {
                let problem = Problem::device(&error);
                tracing::warn!(reason = problem.kind(), "the microphone failed");
                during(&app, turn, |inner| {
                    if inner.wants() == Some(Attention::Name) {
                        inner.close();
                        inner.name_failed = Some(Instant::now());
                        inner.name_problem = Some(problem.text);
                    } else {
                        inner.refuse(problem);
                    }
                });
                false
            }
        };
        if !going {
            return;
        }
    }
}

/// Whether its name was meant for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Call {
    ForIt,
    /// Something in the middle of a sentence sounded a little like it.
    ByChance,
    /// It was surely not the user, and they want nobody else to be heard.
    BySomebodyElse,
}

/// Somebody has said its name, or "stop" while it was speaking. The microphone listens
/// to everything from here on.
///
/// Only the name depends on `call`. A "stop" counts, whoever says it.
fn was_called(app: &AppHandle, turn: u64, word: usize, call: Call) -> bool {
    let (mut is_name, mut is_trial, mut was_awake) = (false, false, false);
    let (mut is_own, mut is_no_call) = (false, false);
    let going = during(app, turn, |inner| {
        let mut found = None;
        if let Some(open) = &mut inner.open {
            is_name = word < open.names;
            open.attention = Attention::All;
            found = open.words.get(word).cloned();
        }
        is_own = found.is_some_and(|found| inner.says_itself(&found, Instant::now()));
        is_no_call = is_name && call != Call::ForIt && inner.trial.is_none();
        if is_own || is_no_call {
            // It goes back to listening for these words only.
            return;
        }
        if is_name && let Some(trial) = inner.trial.take() {
            is_trial = true;
            // Nobody may be waiting for it any more.
            let _ = trial.send(());
            return;
        }
        if is_name {
            // At once: what they say in the same breath is for Sky-Dev.
            was_awake = inner.opens();
            inner.called = Some(Instant::now());
            // They want to say something else.
            inner.hush();
        }
    });
    if is_own {
        tracing::info!("heard a word that it said itself");
    }
    if is_no_call {
        tracing::info!(?call, "heard its name, and does not open");
        if call == Call::BySomebodyElse {
            left_out::count(app, LeftOut::SomebodyElse);
        }
    }
    if !going || is_trial || is_own || is_no_call {
        return going;
    }
    tracing::info!(is_name, was_awake, "heard a word that it knows");
    if !is_name {
        agent::stop(app);
    } else if !was_awake {
        has_woken(app, Woken::ByName);
    }
    true
}

/// Turns what was said into text, and acts on it.
async fn understand_all(
    app: AppHandle,
    turn: u64,
    mut queue: mpsc::UnboundedReceiver<Work>,
    cancel: CancellationToken,
) {
    let mut listener: Option<Listener> = None;
    let mut sent = VecDeque::new();
    // When the user has pressed Esc twice.
    let mut taken_back: Option<Instant> = None;
    // What has come in while something else became text.
    let mut waiting: VecDeque<Work> = VecDeque::new();
    loop {
        let work = match waiting.pop_front() {
            Some(work) => work,
            None => match queue.recv().await {
                Some(work) => work,
                None => return,
            },
        };
        while let Ok(later) = queue.try_recv() {
            waiting.push_back(later);
        }
        if !with(&app, |inner| inner.turn == turn) {
            return;
        }
        // Not before anybody needs it: the name is found without.
        let listener = match &listener {
            Some(listener) => listener,
            None => {
                let language = language(&app);
                let found = blocking(&app, move |models| models.listener(language)).await;
                match found {
                    Ok(found) => {
                        found.prepare().await;
                        let live = found.live();
                        during(&app, turn, |inner| {
                            if let Some(open) = &mut inner.open {
                                open.live = live;
                            }
                        });
                        &*listener.insert(found)
                    }
                    Err(error) => {
                        let problem = Problem::nobody_listens(&error);
                        tracing::info!(reason = problem.kind(), "cannot understand speech");
                        during(&app, turn, |inner| inner.refuse(problem));
                        return;
                    }
                }
            }
        };
        let Work::Understand(mut said) = work else {
            continue;
        };
        if !waiting.is_empty() && said.is_too_late() {
            left_out::count(&app, LeftOut::TooLate);
            during(&app, turn, |inner| {
                inner.pending = inner.pending.saturating_sub(1);
            });
            continue;
        }
        let held = said.utterance.was_held();
        let last_sound = said.last_sound();
        // With the talk key down, or after its name, the user is the one who speaks.
        let is_theirs = held || said.called;
        let own = !is_theirs && with(&app, |inner| inner.heard_itself(said.began, last_sound));
        // The talk key is only down for the user. Without it, everybody in the room and the
        // television sound alike to whoever turns speech into text, so they never get there.
        let is_clear = is_theirs || said.utterance.is_clear();
        let who = if held || own || !is_clear {
            Who::Them
        } else {
            let ends = with(&app, |inner| {
                inner.at_work || inner.asked.is_some() || inner.thinking.is_some()
            });
            owner::who(&app, &said.utterance, ends).await
        };
        // It may be a "stop". Whoever turns speech into text elsewhere does not get to hear
        // somebody who may not be the user, so this computer looks for that word by itself.
        let who = if who == Who::Perhaps && !listener.is_here() {
            if wake::hears_a_stop(&app, &said.utterance).await {
                tracing::info!("somebody has said stop");
                agent::stop(&app);
            }
            Who::SomebodyElse
        } else {
            who
        };
        if who == Who::SomebodyElse || !is_clear {
            with(&app, Inner::was_somebody_else);
        }
        let outcome = if own {
            left_out::count(&app, LeftOut::ItsOwnVoice);
            Outcome::Done
        } else if !is_clear {
            left_out::count(&app, LeftOut::NoSpeech);
            Outcome::Done
        } else if who == Who::SomebodyElse {
            left_out::count(&app, LeftOut::SomebodyElse);
            if said.called {
                // Perhaps it was the user after all.
                Outcome::Told {
                    note: language(&app).another_voice(&shortcut(&app)),
                    aloud: false,
                }
            } else {
                Outcome::Done
            }
        } else if taken_back.is_some_and(|at| said.ended <= at) {
            tracing::info!("dropped what was said before Esc");
            Outcome::Done
        } else {
            let was_only_called = !held && with(&app, |inner| inner.was_only_called(last_sound));
            let cancel = cancel.child_token();
            let ahead = said.ahead.take();
            let understood = understand(
                &app,
                listener,
                &cancel,
                &mut sent,
                &said,
                ahead,
                was_only_called,
                who,
            );
            // It says that it is thinking from here on, and no task hears Esc yet.
            let (watching, outcome) = if agent::situation(&app) == Situation::Idle {
                tokio::join!(agent::hears_esc(&app, &cancel), understood)
            } else {
                (None, understood.await)
            };
            if cancel.is_cancelled() {
                taken_back = Some(Instant::now());
            }
            // What begins now hears Esc by itself after a moment.
            if watching.is_some() {
                tauri::async_runtime::spawn(async move {
                    sleep(agent::TO_HEAR_BY_ITSELF).await;
                    drop(watching);
                });
            }
            outcome
        };
        let mut answer = None;
        let going = during(&app, turn, |inner| {
            inner.pending = inner.pending.saturating_sub(1);
            if who != Who::SomebodyElse && is_clear {
                inner.has_happened();
            }
            if held && !inner.key_down {
                inner.key_speech = false;
            }
            match outcome {
                Outcome::Done => {}
                Outcome::Told { note, aloud } => {
                    if aloud {
                        inner.view.said = Some(note.clone());
                        answer = Some(note);
                    } else {
                        inner.view.note = Some(note);
                    }
                }
                Outcome::Failed(problem) => inner.refuse(problem),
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

/// `was_only_called` says that hardly more can have been said than its name.
#[allow(clippy::too_many_arguments)]
async fn understand(
    app: &AppHandle,
    listener: &Listener,
    cancel: &CancellationToken,
    sent: &mut VecDeque<Instant>,
    said: &Said,
    ahead: Option<Ahead>,
    was_only_called: bool,
    who: Who,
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

    let (language, name) = (language(app), short_name(app));
    tracing::info!(
        speech_ms = utterance.duration().as_millis() as u64,
        waited_ms = ended.elapsed().as_millis() as u64,
        held,
        listener = listener.name(),
        "turning speech into text"
    );
    let is_live = ahead.is_some();
    let request = async {
        // Most of it is there already.
        if let Some(ahead) = ahead {
            match cancel.run_until_cancelled(ahead.finish(utterance)).await {
                Some(Ok(transcript)) => return Ok(transcript),
                Some(Err(_)) => {}
                None => return Err(ProviderError::Cancelled),
            }
        }
        listener.listen(&utterance.wav(), language, cancel).await
    };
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
            tracing::warn!(listener = listener.name(), %error, "speech was not understood");
            return Outcome::Failed(Problem::not_understood(&error, listener));
        }
    };

    tracing::info!(
        is_live,
        ms = ended.elapsed().as_millis() as u64,
        "speech is text"
    );
    if cancel.is_cancelled() {
        record(app, listener, transcript.usage, transcript.timing);
        return Outcome::Done;
    }
    if listener.is_here() && transcript.timing.total > SLOW {
        says_that_it_is_slow(app, transcript.timing.total);
    }
    let arrived = Instant::now();
    let is_own =
        |inner: &mut Inner| inner.has_said(&transcript.text, said.began, said.last_sound());
    if !held && with(app, is_own) {
        left_out::count(app, LeftOut::ItsOwnVoice);
        record(app, listener, transcript.usage, transcript.timing);
        return Outcome::Done;
    }
    let addressed = names::without_name(&transcript.text, &name);
    let text = &*addressed.text;
    if addressed.by_name && text.is_empty() {
        // Now they will say what they want, or have done so while this became text.
        change(app, |inner| {
            inner.called = Some(ended);
            inner.hush();
        });
        record(app, listener, transcript.usage, transcript.timing);
        return Outcome::Done;
    }
    let was_called = said.called
        || with(app, |inner| {
            let follows = |at: &mut Instant| *at <= said.began && said.began < *at + CALLED_FOR;
            inner.called.take_if(follows).is_some()
        });
    // What follows the beginning of a task in the same breath belongs to it.
    let called = held || was_called || addressed.by_name || agent::has_just_begun(app, said.began);
    let (saw_marks, is_busy, asked, cut_short) = with(app, |inner| {
        let cut_short = inner.cut_short;
        (
            held && inner.saw_marks,
            inner.speaking.is_some() || inner.thinking.is_some(),
            inner.view.said.as_deref().is_some_and(ends_with_a_question),
            cut_short.is_some_and(|at| said.began < at + CALLED_FOR),
        )
    });
    let situation = agent::situation(app);
    let now = Now {
        mac: cfg!(target_os = "macos"),
        guides: agent::guides(app),
        guided: agent::has_guided(app),
        drawn: saw_marks || agent::marks::can_be_cleared(app),
        busy: is_busy || situation != Situation::Idle,
        asked,
        cut_short,
        last: agent::last_spoken(app),
    };
    let mut action = words::decide(situation, words::understand(text, &now), called);
    let ends = matches!(action, Action::Stop | Action::Pause | Action::Close);
    let is_nothing = matches!(action, Action::Ignore(Why::Nothing));
    let is_clear = ends || matches!(action, Action::Resume);
    // A "stop" and a "no" count, whoever says them.
    let is_for_everybody = matches!(action, Action::Stop | Action::Pause)
        || agent::is_asking_for_a_yes(app) && allow::is_refused(text, false);
    if who == Who::Perhaps && !is_for_everybody {
        record(app, listener, transcript.usage, transcript.timing);
        return Outcome::Done;
    }
    if was_called && (is_nothing || was_only_called && !is_clear) {
        // They have said its name, and not yet what they want.
        change(app, |inner| inner.called = Some(ended));
        record(app, listener, transcript.usage, transcript.timing);
        return Outcome::Done;
    }
    // What was begun before the question is no answer to it.
    let is_later = with(app, |inner| {
        inner.asked.is_none_or(|(_, since)| said.began >= since)
    });
    let is_done = words::says_done(text);
    if !ends && is_later && agent::answer_aloud(app, text, is_done, called) {
        record(app, listener, transcript.usage, transcript.timing);
        return Outcome::Done;
    }
    if is_later && agent::is_asking(app) {
        action = action.answering(text);
    } else if !called && agent::is_elsewhere(app) {
        action = action.heard_elsewhere();
    }
    if !called && matches!(action, Action::Start(_)) && agent::talk::answers_in_writing(app) {
        // Whoever types something did not begin to say it.
        action = Action::Ignore(Why::NeedsName);
    }
    // It was said in another language than the chosen one.
    let is_foreign = matches!(&action, Action::Start(text) if !language.fits(text));
    tracing::info!(
        action = action.name(),
        called,
        is_foreign,
        since_speech_ms = ended.elapsed().as_millis() as u64,
        "voice command"
    );
    if is_nothing && text.is_empty() {
        left_out::count(app, LeftOut::NoSpeech);
    } else if is_nothing && words::is_noise(text) {
        left_out::count(app, LeftOut::OnlyThanks);
    }
    if !matches!(action, Action::Ignore(Why::Nothing)) {
        change(app, |inner| inner.shows_request(transcript.text.trim()));
    }
    // It does what they say, so this is the one to listen to.
    let is_accepted = matches!(action, Action::Start(_) | Action::Tell(_));
    let has_focus = with(app, |inner| inner.focus.is_some());
    if !is_foreign && (called || is_accepted && !has_focus) {
        owner::attend_to(app, utterance).await;
    }
    let heard = Words {
        text,
        began: said.began,
        pointer: said.pointer,
    };
    let outcome = if is_foreign {
        Outcome::Told {
            note: language.speak_this().to_owned(),
            aloud: true,
        }
    } else {
        act(app, action, &heard, arrived).await
    };
    record(app, listener, transcript.usage, transcript.timing);
    outcome
}

/// Whether an answer expects one.
fn ends_with_a_question(text: &str) -> bool {
    text.trim_end().ends_with('?')
}

/// What the user said, without its name.
struct Words<'a> {
    text: &'a str,
    began: Instant,
    /// Where the pointer was when they had said it.
    pointer: Option<Point>,
}

/// `understood` is when Sky-Dev knew what was said.
async fn act(app: &AppHandle, action: Action, heard: &Words<'_>, understood: Instant) -> Outcome {
    // A hint about how to be heard. Reading it out would only add to the
    // sound in the room.
    let hint = |note: String| Outcome::Told { note, aloud: false };
    // Why something that was asked for did not begin.
    let told = |note: String| Outcome::Told { note, aloud: true };
    let language = language(app);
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
        Action::Close => {
            agent::stop(app);
            go_to_sleep(app);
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
        Action::DoIt => match agent::do_it(app, true).await {
            Ok(()) => Outcome::Done,
            Err(error) => told(error.to_string()),
        },
        Action::Clear => {
            agent::marks::clear(app);
            Outcome::Done
        }
        Action::Greet => {
            if with(app, |inner| inner.greets(Instant::now())) {
                told(language.hello_back().to_owned())
            } else {
                Outcome::Done
            }
        }
        Action::Start(text) => {
            match agent::talk::begin(app, Told::spoken(text, heard.pointer)) {
                // The answer comes in a moment.
                Ok(()) => Outcome::Done,
                Err(error) => told(error.to_string()),
            }
        }
        Action::Tell(text) => match agent::tell(app, &Told::spoken(text, heard.pointer)) {
            Ok(()) => hint(language.heard_it().to_owned()),
            Err(error) => told(error.to_string()),
        },
        Action::Ignore(Why::Nothing) => Outcome::Done,
        Action::Ignore(Why::Elsewhere) => hint(format!(
            "The step is in another app, and Sky-Dev waits until you are back. To go on from here, say “{}” first, or hold {} while you speak.",
            wake::to_call(&short_name(app)),
            shortcut(app)
        )),
        Action::Ignore(Why::NeedsName) => {
            if let Some(how) = agent::how_to_answer(app) {
                return hint(how.to_owned());
            }
            // Some names only count with a "hey" in the letters of another language.
            hint(language.say_my_name(&wake::to_call(&short_name(app))))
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

/// Shows what Sky-Dev answers. A sentence that comes later is put behind the ones that
/// are there, if `goes_on` says so.
pub fn show_answer(app: &AppHandle, text: &str, goes_on: bool) {
    change(app, |inner| {
        match &mut inner.view.said {
            Some(said) if goes_on => {
                said.push(' ');
                said.push_str(text);
            }
            said => *said = Some(text.to_owned()),
        }
        let letters = inner
            .view
            .said
            .as_ref()
            .map_or(0, |said| said.chars().count());
        inner.has_shown(letters);
        // Why another voice says this belongs to all of it.
        if !goes_on {
            inner.view.note = None;
        }
    });
}

/// Shows what somebody has typed, or answered aloud, like everything else that they say.
pub fn show_request(app: &AppHandle, text: &str) {
    change(app, |inner| inner.shows_request(text));
}

/// Says in writing that something about talking did not work, or how it does.
pub fn show_note(app: &AppHandle, note: String) {
    change(app, |inner| inner.view.note = Some(note));
}

/// Once, and it stays the user's choice: with ElevenLabs, their voice leaves the computer.
fn says_that_it_is_slow(app: &AppHandle, took: Duration) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let is_new = blocking(&app, |models| {
            let database = &models.database;
            let was_told: Option<bool> = database.setting(TOLD_IT_IS_SLOW)?;
            database.save_setting(TOLD_IT_IS_SLOW, &true)?;
            Ok(was_told.is_none())
        });
        if is_new.await.unwrap_or(false) {
            show_note(&app, language(&app).speech_is_slow_here(took));
        }
    });
}

fn record(app: &AppHandle, listener: &Listener, usage: Usage, timing: Timing) {
    listener.log_speed("speech", timing);
    let used = listener.used(TASK, usage);
    let app = app.clone();
    // Nobody waits for this.
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = app.state::<Models>().database.add_usage(&used) {
            tracing::error!(%error, "could not record what speech-to-text used");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG_AGO: Duration = Duration::from_secs(60);

    fn problem() -> Problem {
        Problem::new("It does not work.", Help::Retry)
    }

    fn awake() -> Inner {
        Inner {
            awake: true,
            ..Inner::default()
        }
    }

    fn with_a_name() -> VoiceSettings {
        VoiceSettings {
            name: "Jarvis".to_owned(),
            hears_name: true,
            ..VoiceSettings::default()
        }
    }

    fn at(ms: u64) -> Instant {
        // Every test counts from its own start.
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *START.get_or_init(Instant::now) + Duration::from_millis(ms)
    }

    fn spoke(from: u64, until: Option<u64>) -> Spoke {
        Spoke {
            from: at(from),
            until: until.map(at),
            echo: Duration::from_millis(700),
            is_left_out: false,
        }
    }

    #[test]
    fn settings_from_before_there_were_names_are_kept() {
        let fresh: VoiceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(fresh, VoiceSettings::default());
        assert_eq!(fresh.shortcut, "Ctrl+Space");
        assert!(fresh.while_working && fresh.speaks && fresh.shows_asleep);
        assert!(!fresh.hears_name && !fresh.talks_over);
        assert_eq!((&*fresh.name, fresh.voice), ("", None));

        let old = r#"{"shortcut":"Alt+F8","onOpen":false,"whileWorking":true,"speaks":false}"#;
        let old: VoiceSettings = serde_json::from_str(old).unwrap();
        assert_eq!(old.shortcut, "Alt+F8");
        assert!(old.while_working && !old.speaks);
        // They did not want to be listened to. That is looked at once, and not kept.
        assert_eq!(old.listened_on_open, Some(false));
        let saved = serde_json::to_string(&old).unwrap();
        assert!(!saved.contains("onOpen"), "{saved}");
    }

    #[test]
    fn a_second_hello_within_a_minute_gets_no_answer() {
        let mut inner = awake();
        let answers = [0, 5000, 59_000, 61_000, 70_000].map(|ms| inner.greets(at(ms)));
        assert_eq!(answers, [true, false, false, true, false]);
        for language in [Language::English, Language::Hindi, Language::Kannada] {
            assert!(!language.hello_back().contains('?'));
        }
    }

    /// Once, it wrote 100,000 lines into the log in twenty seconds: a voice was to be learned,
    /// nobody turned speech into text, and it tried again at once every time.
    #[test]
    fn whatever_fails_is_not_tried_without_end() {
        for teaches in [true, false] {
            let mut inner = Inner {
                teacher: teaches.then(|| oneshot::channel().0),
                ..awake()
            };
            let mut tries = Vec::new();
            for ms in 0..20_000 {
                if inner.wants().is_some() && inner.may_open(at(ms)) {
                    tries.push(ms);
                    inner.has_not_opened(at(ms));
                    inner.refuse(problem());
                    if !teaches {
                        // Something else has put it aside.
                        inner.refused = false;
                    }
                }
            }
            let expected: &[u64] = if teaches {
                &[0]
            } else {
                &[0, 1000, 3000, 7000, 15_000]
            };
            assert_eq!(tries, expected, "{teaches}");
        }
        // Whoever presses the key does not have to wait.
        let mut inner = awake();
        inner.has_not_opened(at(0));
        assert!(!inner.may_open(at(1)));
        inner.may_try_again();
        assert!(inner.may_open(at(1)) && !inner.refused);
        // However long it goes on, the pause stays short enough for somebody who has fixed it.
        inner.failures = u32::MAX;
        inner.failed = Some(at(0));
        assert!(inner.may_open(at(30_000)));
    }

    #[test]
    fn the_microphone_is_open_for_what_is_needed() {
        use Attention::{All, Name};
        // Asleep without a name, it hears nothing at all.
        assert_eq!(Inner::default().wants(), None);
        let asleep = || Inner {
            settings: with_a_name(),
            ..Inner::default()
        };
        assert_eq!(asleep().wants(), Some(Name));
        type Change = fn(&mut Inner);
        let changes: [(&str, Change, Option<Attention>); 17] = [
            ("awake", |inner| inner.awake = true, Some(All)),
            ("the talk key", |inner| inner.key_down = true, Some(All)),
            ("its last words", |inner| inner.key_speech = true, Some(All)),
            (
                "at work",
                |inner| (inner.awake, inner.at_work) = (true, true),
                Some(All),
            ),
            (
                "at work, and only for its name",
                |inner| {
                    (inner.awake, inner.at_work) = (true, true);
                    inner.settings.while_working = false;
                },
                Some(Name),
            ),
            (
                "at work, with a question",
                |inner| {
                    (inner.awake, inner.at_work) = (true, true);
                    inner.asked = Some((1, Instant::now()));
                    inner.settings.while_working = false;
                },
                Some(All),
            ),
            (
                "called at work",
                |inner| {
                    (inner.awake, inner.at_work) = (true, true);
                    inner.settings.while_working = false;
                    inner.called = Some(Instant::now());
                },
                Some(All),
            ),
            // The user has to do something about it first.
            (
                "refused",
                |inner| (inner.awake, inner.refused) = (true, true),
                None,
            ),
            (
                "the name does not work",
                |inner| inner.name_failed = Some(Instant::now()),
                None,
            ),
            (
                "the switch is off",
                |inner| inner.settings.hears_name = false,
                None,
            ),
            (
                "the switch is off, but the name is tried out",
                |inner| {
                    inner.settings.hears_name = false;
                    inner.trial = Some(oneshot::channel().0);
                },
                Some(Name),
            ),
            (
                "only open for somebody who types",
                |inner| (inner.awake, inner.rests) = (true, true),
                Some(Name),
            ),
            (
                "they type, and want to say something",
                |inner| (inner.awake, inner.rests, inner.key_down) = (true, true, true),
                Some(All),
            ),
            ("locked", |inner| inner.is_locked = true, None),
            (
                "locked while awake",
                |inner| (inner.awake, inner.is_locked) = (true, true),
                None,
            ),
            ("dark", |inner| inner.is_dark = true, None),
            // They are talking with it, and touch nothing.
            (
                "dark while awake",
                |inner| (inner.awake, inner.is_dark) = (true, true),
                Some(All),
            ),
        ];
        for (name, change, wants) in changes {
            let mut inner = asleep();
            change(&mut inner);
            assert_eq!(inner.wants(), wants, "{name}");
        }
    }

    #[test]
    fn whoever_wakes_it_by_name_is_listened_to_at_once() {
        let mut inner = Inner {
            settings: with_a_name(),
            ..Inner::default()
        };
        inner.view.said = Some("Good night.".to_owned());
        inner.view.problem = Some(problem());
        assert_eq!(inner.wants(), Some(Attention::Name));
        assert!(!inner.opens());
        // Otherwise "Hey Jarvis, open my mail" would lose its second half.
        assert_eq!(inner.wants(), Some(Attention::All));
        assert!(inner.view.said.is_none() && inner.view.problem.is_none());
        // Called once more, it keeps what is on the card.
        inner.view.said = Some("Yes?".to_owned());
        assert!(inner.opens());
        assert!(inner.view.said.is_some());
    }

    #[test]
    fn while_it_speaks_it_listens_for_a_few_words_only() {
        use Attention::{All, Over};
        let mut inner = awake();
        inner.spoke.push_back(spoke(1000, None));
        assert_eq!(inner.attention(at(2000)), Some(Over));
        inner.spoke[0].until = Some(at(3000));
        // Its last word is still in the room.
        assert_eq!(inner.attention(at(3500)), Some(Over));
        assert_eq!(inner.attention(at(3700)), Some(All));

        // Its name cuts it short, and what follows is for it.
        inner.called = Some(at(2990));
        assert_eq!(inner.attention(at(3100)), Some(All));
        // The answer to that comes later.
        inner.spoke.push_back(spoke(5000, None));
        assert_eq!(inner.attention(at(5100)), Some(Over));

        // The microphone knows its voice, and the user wants to talk over it.
        inner.spoke[1].is_left_out = true;
        assert_eq!(inner.attention(at(5100)), Some(Over));
        inner.settings.talks_over = true;
        assert_eq!(inner.attention(at(5100)), Some(All));

        // It has gone to its corner, and still reads out what came of a task.
        inner.awake = false;
        inner.settings = with_a_name();
        assert_eq!(inner.attention(at(5100)), Some(Over));
        inner.spoke[1].until = Some(at(6000));
        assert_eq!(inner.attention(at(9000)), Some(Attention::Name));
    }

    #[test]
    fn sky_dev_does_not_take_its_own_voice_for_a_request() {
        // It spoke from the first second to the third.
        let inner = Inner {
            spoke: VecDeque::from([spoke(1000, Some(3000))]),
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
                inner.heard_itself(at(from), at(until)),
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
                spoke: inner.spoke.clone(),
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
            spoke: VecDeque::from([spoke(1000, Some(3000)), spoke(8000, None)]),
            ..Inner::default()
        };
        assert!(speaking.heard_itself(at(8500), at(60_000)));
        assert!(!speaking.heard_itself(at(5000), at(6000)));
        // What it said before that is not forgotten: sound from then may
        // still be waiting to be looked at.
        assert!(speaking.heard_itself(at(1500), at(2500)));
        // And nothing is its own, if it never spoke.
        assert!(!Inner::default().heard_itself(at(0), at(9000)));
        // Nor if the microphone leaves it out, for somebody who talks over it.
        let mut over = speaking;
        over.spoke
            .iter_mut()
            .for_each(|spoke| spoke.is_left_out = true);
        assert!(over.heard_itself(at(1500), at(2500)));
        over.settings.talks_over = true;
        assert!(!over.heard_itself(at(1500), at(2500)));
    }

    #[test]
    fn it_remembers_only_the_last_few_things_it_said() {
        let mut inner = Inner::default();
        for _ in 0..SPOKE_KEPT + 3 {
            inner.began_speaking(Duration::ZERO, true, "One.");
            // The next sentence of the same answer.
            inner.began_speaking(Duration::ZERO, true, "Two.");
            assert!(inner.is_audible());
            inner.ended_speaking();
        }
        assert_eq!(inner.spoke.len(), SPOKE_KEPT);
        assert!(!inner.is_audible());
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
        inner.began_speaking(Duration::ZERO, true, "Hello.");
        assert!(inner.hush());
        assert!(cancel.is_cancelled());
        // From now on its voice fades from the room.
        assert!(inner.speaking.is_none() && !inner.is_audible());
        assert!(inner.cut_short.is_some());
        inner.began_speaking(Duration::ZERO, true, "Something else.");
        assert!(inner.cut_short.is_none());
        // Nothing to end is no trouble either.
        assert!(!Inner::default().hush());
    }

    #[test]
    fn it_goes_to_sleep_when_nobody_wants_anything() {
        let now = at(100_000);
        let quiet = || Inner {
            last_sign: Some(at(1000)),
            ..awake()
        };
        assert!(quiet().is_quiet(now));
        assert!(!quiet().is_quiet(at(1000) + QUIET - Duration::from_millis(1)));
        let reasons: [fn(&mut Inner); 8] = [
            |inner| inner.awake = false,
            |inner| inner.at_work = true,
            |inner| inner.asked = Some((1, at(0))),
            |inner| inner.key_down = true,
            |inner| inner.hearing = Some(at(0)),
            |inner| inner.pending = 1,
            |inner| inner.thinking = Some(CancellationToken::new()),
            |inner| {
                inner.speaking = Some(Speaking {
                    id: 1,
                    cancel: CancellationToken::new(),
                });
            },
        ];
        for reason in reasons {
            let mut inner = quiet();
            reason(&mut inner);
            assert!(!inner.is_quiet(now + LONG_AGO));
        }
    }

    #[test]
    fn whoever_reads_is_given_the_time_for_it() {
        let mut inner = awake();
        inner.has_shown(1000);
        let now = Instant::now();
        assert!(!inner.is_quiet(now + QUIET + TO_READ * 900));
        // A noise in the room does not take that away.
        inner.has_happened();
        assert!(!inner.is_quiet(now + QUIET + TO_READ * 900));
        assert!(inner.is_quiet(now + QUIET + TO_READ * 1100));

        // Somebody who still has the keyboard in the card says something after all.
        inner.rests = true;
        inner.has_happened();
        assert!(!inner.rests);
    }

    #[test]
    fn nobody_talks_over_what_the_microphone_hears() {
        let mut inner = awake();
        inner.settings.talks_over = true;
        inner.began_speaking(Duration::from_millis(250), true, "One.");
        assert_eq!(inner.attention(Instant::now()), Some(Attention::All));
        // From the second sentence on, the microphone hears it too.
        inner.began_speaking(Duration::from_millis(700), false, "Two.");
        assert_eq!(inner.spoke.len(), 1);
        assert_eq!(inner.spoke[0].echo, Duration::from_millis(700));
        assert_eq!(inner.attention(Instant::now()), Some(Attention::Over));
        inner.began_speaking(Duration::from_millis(250), true, "Three.");
        assert_eq!(inner.attention(Instant::now()), Some(Attention::Over));
    }

    #[test]
    fn it_does_not_follow_a_word_that_it_says_itself() {
        let mut inner = awake();
        let now = Instant::now;
        assert!(!inner.says_itself("stop", now()));
        inner.began_speaking(Duration::from_secs(9), true, "Hey, Jarvis here.");
        inner.began_speaking(Duration::from_secs(9), true, "Click “Stop”.");
        for (word, own) in [
            ("stop", true),
            ("Hey Jarvis", true),
            ("open Jarvis", false),
            ("be quiet", false),
        ] {
            assert_eq!(inner.says_itself(word, now()), own, "{word}");
        }
        // It says that once. The second time, it was somebody else.
        assert!(!inner.says_itself("stop", now()));

        // The next thing that it says has other words.
        inner.ended_speaking();
        inner.began_speaking(Duration::from_secs(9), true, "रुकिए। ठीक है।");
        assert!(!inner.says_itself("stop", now()) && inner.says_itself("ठीक है", now()));
        // The word is told a moment after it was said.
        inner.ended_speaking();
        assert!(inner.says_itself("रुकिए", now()));
        assert!(!inner.says_itself("रुकिए", now() + Duration::from_secs(10)));
    }

    #[test]
    fn only_whole_words_count_as_its_own() {
        let mut inner = awake();
        let now = Instant::now;
        inner.began_speaking(Duration::ZERO, true, "Christopher Columbus was no king.");
        assert!(!inner.says_itself("stop", now()));
        inner.began_speaking(Duration::ZERO, true, "Nobody stopped his nonstop trip.");
        assert!(inner.says_itself("stop", now()));
        assert!(!inner.says_itself("stop", now()));
    }

    #[test]
    fn it_does_not_answer_its_own_sentence() {
        let mut inner = awake();
        inner.began_speaking(
            Duration::from_secs(9),
            true,
            "Shall I send it to Ana, or do you?",
        );
        let began = Instant::now();
        for (heard, own) in [
            ("Send it to Ana.", true),
            ("shall I send it", true),
            ("Send it to Bob.", false),
            // An answer.
            ("Send it.", false),
            ("I do.", false),
            ("", false),
        ] {
            let until = began + Duration::from_secs(2);
            assert_eq!(inner.has_said(heard, began, until), own, "{heard}");
        }
        inner.ended_speaking();
        let silent = Instant::now();
        // The last of it is still in the room.
        assert!(inner.has_said("Send it to Ana.", began, silent));
        // Somebody has cut it short with its name, and picks one of the choices.
        let until = silent + Duration::from_millis(1200);
        assert!(!inner.has_said("Send it to Ana.", silent, until));
        // Somebody repeats it later.
        let later = began + Duration::from_secs(20);
        assert!(!inner.has_said("Send it to Ana.", later, later));
    }

    #[test]
    fn what_was_said_to_others_does_not_count_for_the_talk_key() {
        let now = at(2000);
        let works = || Inner {
            at_work: true,
            hearing: Some(at(0)),
            ..awake()
        };
        // A task runs, and somebody in the room is talking.
        assert_eq!(works().earlier(now), Earlier::IsApart);
        // Without a task, that is for Sky-Dev.
        let mut talks = works();
        talks.at_work = false;
        assert_eq!(talks.earlier(now), Earlier::Counts);
        // They have only just begun, before they had the key down.
        let mut begins = works();
        begins.hearing = Some(at(1800));
        assert_eq!(begins.earlier(now), Earlier::Counts);
        // It may be the answer, or what they want after its name.
        let mut asked = works();
        asked.asked = Some((1, now));
        assert_eq!(asked.earlier(now), Earlier::Counts);
        let mut called = works();
        called.called = Some(now);
        assert_eq!(called.earlier(now), Earlier::Counts);
        // Its own voice is in it.
        let mut speaks = awake();
        speaks.spoke.push_back(spoke(0, None));
        assert_eq!(speaks.earlier(at(500)), Earlier::IsLeftOut);
    }

    #[test]
    fn nobody_reads_an_answer_that_is_gone() {
        let mut inner = awake();
        inner.has_shown(3000);
        inner.awake = false;
        assert!(!inner.opens());
        assert!(inner.is_quiet(Instant::now() + QUIET));
        // While it stays open, there is still time for it, until they ask something else.
        inner.has_shown(3000);
        assert!(inner.opens());
        assert!(!inner.is_quiet(Instant::now() + QUIET));
        inner.shows_request("What time is it?");
        assert!(inner.is_quiet(Instant::now() + QUIET));
    }

    #[test]
    fn its_name_alone_is_no_request() {
        // It was cut short in the third second.
        let mut inner = awake();
        inner.spoke.push_back(spoke(1000, Some(3000)));
        assert!(inner.was_only_called(at(2900)));
        assert!(inner.was_only_called(at(3200)));
        // Somebody said more than the name.
        assert!(!inner.was_only_called(at(3400)));
        // Its own voice is not in what the microphone hears.
        inner.spoke[0].is_left_out = true;
        assert!(!inner.was_only_called(at(2900)));
        assert!(!awake().was_only_called(at(0)));
    }

    #[test]
    fn giving_up_waits_for_the_user() {
        let mut inner = Inner {
            key_speech: true,
            opening: true,
            pending: 2,
            hearing: Some(Instant::now()),
            turn: 7,
            ..awake()
        };
        inner.refuse(problem());
        assert_eq!(inner.wants(), None);
        assert!(!inner.opening && !inner.key_speech && inner.hearing.is_none());
        assert_eq!(inner.pending, 0);
        // Whatever still arrives from before is dropped.
        assert_eq!(inner.turn, 8);
        assert_eq!(inner.view.problem, Some(problem()));
        // It stays open, with a line to type in.
        assert!(inner.awake);
    }

    #[test]
    fn what_was_said_stays_out_of_the_log() {
        let view = VoiceView {
            heard: Some("my bank password".to_owned()),
            said: Some("your bank".to_owned()),
            note: Some("a note".to_owned()),
            ..VoiceView::default()
        };
        let logged = format!("{view:?}");
        assert!(!logged.contains("bank"), "{logged}");
        assert!(!logged.contains("a note"), "{logged}");
    }

    #[test]
    fn the_pages_get_what_they_need() {
        let view = VoiceView {
            awake: true,
            state: State::Understanding,
            hears_name: true,
            held: true,
            speaking: true,
            thinking: false,
            locked: false,
            heard: Some("Hello".to_owned()),
            said: Some("Hi!".to_owned()),
            note: None,
            problem: Some(Problem::new("Choose one.", Help::Voice)),
        };
        assert_eq!(
            serde_json::to_value(view).unwrap(),
            serde_json::json!({
                "awake": true,
                "state": "understanding",
                "hearsName": true,
                "held": true,
                "speaking": true,
                "thinking": false,
                "locked": false,
                "heard": "Hello",
                "said": "Hi!",
                "note": null,
                "problem": { "text": "Choose one.", "help": "voice" },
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

    #[test]
    fn a_question_expects_an_answer() {
        for (text, asks) in [
            ("Shall I open it?", true),
            ("क्या इसे खोलूँ? ", true),
            ("It is open.", false),
            ("", false),
        ] {
            assert_eq!(ends_with_a_question(text), asks, "{text}");
        }
    }
}
