//! What Sky-Dev says aloud: with a voice of ElevenLabs, if the user has chosen one, or
//! else with the one of the computer. The second one sends nothing anywhere. Sky-Dev plays
//! both itself, so that it falls silent at once and the microphone can leave it out.

use std::{
    mem,
    sync::{
        self, Arc, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use sky_core::{Language, SystemSpeaker, aloud};
use sky_platform::speech_speed;
use sky_providers::{CancellationToken, Client, ProviderError, ProviderId, Speaker, Spoken};
use sky_store::UsageRecord;
use sky_voice::{Player, VoiceError};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    sync::{Mutex, mpsc},
    time::sleep,
};

use super::{ChosenVoice, Inner, Speaking, TASK, Voice, change, show_note, with};
use crate::{
    models::{Models, blocking},
    orb,
    platform::System,
};

/// Tells the agent how loud its own voice is, many times a second.
const LEVEL_EVENT: &str = "speech-level";
/// How long its voice is in the room after the last word has left the computer.
const ECHO: Duration = Duration::from_millis(250);
const LOOK_AGAIN: Duration = Duration::from_millis(20);
/// It waits until the user has finished, but not for a room that is never quiet.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long it takes to say a letter. Measured with the voice of Windows, which is quicker
/// than the others.
const TO_SAY: Duration = Duration::from_millis(80);
/// Said when ElevenLabs does not speak.
const UNTIL_THEN: &str = "Until then, your computer speaks, if it knows the language.";

/// The loudspeakers. They are opened with the first sound, and close by themselves while
/// there is none.
static PLAYER: Mutex<Option<Arc<Player>>> = Mutex::const_new(None);
/// The way to ElevenLabs. It is kept, because it remembers which model the account can
/// use.
static MOUTH: Mutex<Option<Arc<Mouth>>> = Mutex::const_new(None);
/// The user knows already why another voice speaks, or none.
static HAS_COMPLAINED: AtomicBool = AtomicBool::new(false);
/// Held by whatever is played. A line that is cut short empties the loudspeakers, and that
/// must not take along the line that comes in its place.
static TURN: Mutex<()> = Mutex::const_new(());
/// The two notes that are still to be played, if any. They come before the next line.
static NOTES: sync::Mutex<Option<bool>> = sync::Mutex::new(None);

struct Mouth {
    client: Client,
    voice: ChosenVoice,
}

/// Something that is said aloud, sentence by sentence, while the rest is still being
/// written. It is over when this is gone and everything has been said.
pub struct Line(mpsc::UnboundedSender<String>);

impl Line {
    /// Takes the place of whatever was being said. `None` if the user does not want to
    /// hear answers, or is talking right now with the talk key down. In front of a locked
    /// computer may be anybody.
    pub fn begin(app: &AppHandle) -> Option<Self> {
        let (id, cancel) = change(app, |inner| {
            if !inner.settings.speaks || inner.key_down || inner.is_locked {
                return None;
            }
            inner.hush();
            inner.said += 1;
            let cancel = CancellationToken::new();
            inner.speaking = Some(Speaking {
                id: inner.said,
                cancel: cancel.clone(),
            });
            Some((inner.said, cancel))
        })?;
        let (sentences, waiting) = mpsc::unbounded_channel();
        tauri::async_runtime::spawn(speak(app.clone(), id, waiting, cancel));
        Some(Self(sentences))
    }

    pub fn push(&self, text: &str) {
        // Nobody may want to hear it any more.
        let _ = self.0.send(text.to_owned());
    }
}

/// Says something aloud in place of whatever was being said. Returns at once.
pub fn say(app: &AppHandle, text: &str) {
    if let Some(line) = Line::begin(app) {
        line.push(text);
    }
}

/// How long it takes until somebody has heard a text, if it is read out.
pub fn time_to_hear(app: &AppHandle, text: &str) -> Duration {
    let (speaks, language) = with(app, |inner| {
        (inner.settings.speaks && !inner.is_locked, inner.language)
    });
    let said = speaks.then(|| aloud(text, language)).flatten();
    let letters = said.map_or(0, |said| said.chars().count());
    TO_SAY
        .div_f32(speech_speed())
        .saturating_mul(u32::try_from(letters).unwrap_or(u32::MAX))
}

/// Two short notes, for somebody who is not looking: it is awake now, or no longer.
pub fn chime(app: &AppHandle, wakes: bool) {
    if !with(app, |inner| inner.settings.speaks && !inner.is_locked) {
        return;
    }
    *notes() = Some(wakes);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _turn = TURN.lock().await;
        play_notes(&app).await;
    });
}

fn notes() -> sync::MutexGuard<'static, Option<bool>> {
    NOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whoever comes first plays them: the chime itself, or what is said right after it.
async fn play_notes(app: &AppHandle) {
    let Some(wakes) = notes().take() else {
        return;
    };
    match player(app).await {
        Ok(player) => player.play(sky_voice::chime(wakes)),
        Err(error) => tracing::debug!(%error, "no sound"),
    }
}

/// Another voice or another key is used from now on.
pub async fn forget_mouth() {
    *MOUTH.lock().await = None;
    HAS_COMPLAINED.store(false, Ordering::Relaxed);
}

/// The loudspeakers that Sky-Dev plays through.
pub async fn player(app: &AppHandle) -> Result<Arc<Player>, VoiceError> {
    let mut kept = PLAYER.lock().await;
    if let Some(player) = kept.as_ref().filter(|player| player.problem().is_none()) {
        return Ok(Arc::clone(player));
    }
    let (echo, own) = (app.state::<Voice>().echo.clone(), app.clone());
    let opened = tauri::async_runtime::spawn_blocking(move || {
        Player::open(echo, move |level| tell_level(&own, level))
    });
    let player = opened.await.map_err(|error| {
        tracing::error!(%error, "opening the loudspeakers was interrupted");
        VoiceError::SpeakersNoAnswer
    })??;
    let player = Arc::new(player);
    *kept = Some(Arc::clone(&player));
    Ok(player)
}

fn tell_level(app: &AppHandle, level: f32) {
    // The next one comes in a moment.
    let _ = app.emit_to(orb::LABEL, LEVEL_EVENT, level);
}

/// One thing that is being said.
struct Voiced<'a> {
    app: &'a AppHandle,
    id: u64,
    cancel: &'a CancellationToken,
    language: Language,
    /// Something of it was handed to the player.
    player: Option<Arc<Player>>,
}

async fn speak(
    app: AppHandle,
    id: u64,
    mut sentences: mpsc::UnboundedReceiver<String>,
    cancel: CancellationToken,
) {
    let _turn = TURN.lock().await;
    play_notes(&app).await;
    let started = Instant::now();
    let mut letters = 0;
    let mut voiced = Voiced {
        app: &app,
        id,
        cancel: &cancel,
        language: super::language(&app),
        player: None,
    };
    while let Some(Some(text)) = cancel.run_until_cancelled(sentences.recv()).await {
        let Some(text) = aloud(&text, voiced.language) else {
            continue;
        };
        letters += text.chars().count();
        voiced.until_they_have_finished().await;
        let player = match player(&app).await {
            Ok(player) => player,
            Err(error) => {
                tracing::warn!(%error, "could not open the loudspeakers");
                complain(&app, error.to_string());
                break;
            }
        };
        voiced.player = Some(Arc::clone(&player));
        if let Some(mouth) = mouth(&app).await
            && voiced.with_elevenlabs(&player, &mouth, &text).await
        {
            continue;
        }
        voiced.with_the_computer(&player, &text).await;
    }
    voiced.until_it_is_said().await;
    // What is said stays out of the log, like what is heard.
    tracing::info!(
        letters,
        ms = started.elapsed().as_millis() as u64,
        cut_short = cancel.is_cancelled(),
        "spoke"
    );
    change(&app, |inner| {
        // Something else may be said by now.
        if is_current(inner, id) {
            inner.speaking = None;
            inner.ended_speaking();
        }
    });
}

fn is_current(inner: &Inner, id: u64) -> bool {
    inner
        .speaking
        .as_ref()
        .is_some_and(|speaking| speaking.id == id)
}

/// The chosen voice, if it is one of ElevenLabs.
async fn mouth(app: &AppHandle) -> Option<Arc<Mouth>> {
    let voice = with(app, |inner| inner.settings.voice.clone())?;
    let mut kept = MOUTH.lock().await;
    if let Some(mouth) = kept.as_ref().filter(|mouth| mouth.voice == voice) {
        return Some(Arc::clone(mouth));
    }
    let client = blocking(app, |models| models.client(ProviderId::ElevenLabs)).await;
    match client {
        Ok(client) => {
            let mouth = Arc::new(Mouth { client, voice });
            *kept = Some(Arc::clone(&mouth));
            Some(mouth)
        }
        Err(error) => {
            complain(app, format!("{error} {UNTIL_THEN}"));
            None
        }
    }
}

/// Says once why something else speaks than the user has chosen, or nothing.
fn complain(app: &AppHandle, why: String) {
    if !HAS_COMPLAINED.swap(true, Ordering::Relaxed) {
        show_note(app, why);
    }
}

/// Who turns a sentence into sound.
enum By<'a> {
    ElevenLabs(&'a Mouth),
    Computer,
}

impl Voiced<'_> {
    fn is_somebody_talking(&self) -> bool {
        with(self.app, |inner| inner.hearing.is_some())
    }

    /// Nobody is talked over.
    async fn until_they_have_finished(&self) {
        let start = Instant::now();
        while self.is_somebody_talking()
            && start.elapsed() < PATIENCE
            && !self.cancel.is_cancelled()
        {
            sleep(LOOK_AGAIN).await;
        }
    }

    /// Returns whether it was said, or at least the beginning of it. The next sentence
    /// is fetched while this one is still being played.
    async fn with_elevenlabs(&self, player: &Player, mouth: &Mouth, text: &str) -> bool {
        let (has_begun, spoken) = self.play(player, By::ElevenLabs(mouth), text).await;
        match spoken {
            Ok(spoken) => {
                if let Some(spoken) = spoken {
                    tracing::info!(
                        model = spoken.model,
                        first_ms = spoken.timing.first.as_millis() as u64,
                        "ElevenLabs spoke"
                    );
                    record(self.app, spoken.model, spoken.usage.nanodollars(None));
                }
                HAS_COMPLAINED.store(false, Ordering::Relaxed);
                true
            }
            Err(ProviderError::Cancelled) => true,
            Err(error) => {
                // The reason inside may quote the text, so it stays out.
                tracing::warn!(%error, "ElevenLabs could not speak");
                let why = error.explain(ProviderId::ElevenLabs);
                complain(self.app, format!("{why} {UNTIL_THEN}"));
                has_begun
            }
        }
    }

    async fn with_the_computer(&self, player: &Player, text: &str) {
        match self.play(player, By::Computer, text).await.1 {
            Ok(_) | Err(ProviderError::Cancelled) => {}
            Err(ProviderError::NoVoice(problem)) => {
                tracing::warn!(problem, "could not speak");
                complain(
                    self.app,
                    format!(
                        "{problem} You can choose a voice of ElevenLabs in Settings, under Name & voice."
                    ),
                );
            }
            Err(error) => tracing::warn!(%error, "could not speak"),
        }
    }

    /// Has a sentence turned into sound, and hands that to the loudspeakers as it comes.
    /// Whoever has begun to talk meanwhile is heard out first. Returns whether anything of
    /// it can be heard, and what it cost, if that is not nothing.
    async fn play(
        &self,
        player: &Player,
        by: By<'_>,
        text: &str,
    ) -> (bool, Result<Option<Spoken>, ProviderError>) {
        let asked = Instant::now();
        let mut has_begun = false;
        let mut kept = Vec::new();
        let mut on_sound = |samples: Vec<i16>| {
            if self.cancel.is_cancelled() {
                return;
            }
            kept.extend(samples);
            if !has_begun && self.is_somebody_talking() && asked.elapsed() < PATIENCE {
                return;
            }
            if !mem::replace(&mut has_begun, true) {
                self.begins(text);
            }
            player.play(mem::take(&mut kept));
        };
        let made = match by {
            By::ElevenLabs(Mouth { client, voice }) => {
                let language = self.language.code();
                let speaking = client.speak(
                    &voice.id,
                    language,
                    text,
                    speech_speed(),
                    &mut on_sound,
                    self.cancel,
                );
                speaking.await.map(Some)
            }
            By::Computer => {
                let speaker = SystemSpeaker::new(System::platform(self.app), self.language);
                let speaking = speaker.speak(text, &mut on_sound, self.cancel);
                speaking.await.map(|()| None)
            }
        };
        if !kept.is_empty() {
            self.until_they_have_finished().await;
            if !self.cancel.is_cancelled() {
                has_begun = true;
                self.begins(text);
                player.play(kept);
            }
        }
        (has_begun, made)
    }

    /// The first sound comes out of the loudspeakers in a moment.
    fn begins(&self, text: &str) {
        let is_left_out = self.app.state::<Voice>().echo.is_working();
        change(self.app, |inner| {
            if is_current(inner, self.id) {
                inner.began_speaking(ECHO, is_left_out, text);
            }
        });
    }

    /// Waits for what was handed to the player, or silences it.
    async fn until_it_is_said(&mut self) {
        let Some(player) = self.player.take() else {
            return;
        };
        while !player.is_done() {
            // Somebody may be waiting to say something else.
            let look_again = self.cancel.run_until_cancelled(sleep(LOOK_AGAIN));
            if look_again.await.is_none() {
                player.stop();
                return;
            }
        }
    }
}

pub fn record(app: &AppHandle, model: &str, nanodollars: Option<u64>) {
    let used = UsageRecord {
        task: TASK.to_owned(),
        task_id: None,
        provider: ProviderId::ElevenLabs.name().to_owned(),
        model: model.to_owned(),
        // It counts letters, and only the money for them is known here.
        input_tokens: 0,
        output_tokens: 0,
        nanodollars,
    };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = app.state::<Models>().database.add_usage(&used) {
            tracing::error!(%error, "could not record what speaking used");
        }
    });
}
