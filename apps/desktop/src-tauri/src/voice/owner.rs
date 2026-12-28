//! Knows the user's voice, so that nobody else in the room is taken for them, and no
//! television. The user teaches it by reading three sentences. What is kept is a list of
//! numbers, on this computer only.

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use sky_voice::Utterance;
use sky_wake::{People, Voiceprint, WakeError};
use tauri::{AppHandle, Manager, path::BaseDirectory};
use tokio::{
    sync::{OnceCell, oneshot},
    time::timeout,
};

use super::{Inner, change, commands, wake, with};
use crate::models::{Models, ModelsError, Result, blocking};

/// Where the voice is kept in the database.
const SETTING: &str = "voiceprint";
/// How many sentences are read to teach it. The settings have as many.
const SENTENCES: usize = 3;
/// Less than this says too little about a voice.
const LONG_ENOUGH: Duration = Duration::from_millis(1800);
const TIME_TO_READ: Duration = Duration::from_secs(20);
/// So much alike the sentences are at least, if one person has read all of them.
const ONE_PERSON: f32 = 0.35;
/// So much alike a voice is at least to be theirs. See crates/wake/model/README.md for how
/// this was measured. The shorter something is, the less can be said about who it was.
const THEIRS: [(Duration, f32); 3] = [
    (Duration::from_millis(1300), 0.36),
    (Duration::from_millis(2200), 0.39),
    (Duration::MAX, 0.41),
];
/// So much alike is whoever calls it by its name.
const CALLS: f32 = 0.30;
/// With this, it is them also from the other end of the room.
const SURELY_THEIRS: f32 = 0.55;
/// A command is no longer than this.
const A_COMMAND: Duration = Duration::from_millis(2500);

/// Somebody else is at least so much quieter than whoever has called it, or sounds as
/// little like them as this. Both leave room for a head that turns away.
const QUIETER: f32 = 0.3;
const UNLIKE: f32 = 0.12;
/// Less than this says nothing about a voice that was heard only once.
const TO_COMPARE: Duration = Duration::from_millis(1200);

/// Whoever has called it, as long as it is awake. It listens to them, and not to the rest
/// of the room. Nothing of this is kept.
pub struct Focus {
    loudness: f32,
    /// How they sound, once they have said enough.
    print: Option<Voiceprint>,
}

impl Focus {
    /// Whether this is surely not them.
    fn is_somebody_else(&self, loudness: f32, print: Option<&Voiceprint>) -> bool {
        let is_unlike = self
            .print
            .as_ref()
            .zip(print)
            .is_some_and(|(theirs, print)| theirs.likeness(print) < UNLIKE);
        is_unlike || loudness < self.loudness * QUIETER
    }
}

/// Tells the settings how loud it is while somebody reads aloud.
pub const LEVEL_EVENT: &str = "microphone-level";

static PEOPLE: OnceCell<Arc<People>> = OnceCell::const_new();
/// The sentences that were read so far.
static READ: Mutex<Vec<Voiceprint>> = Mutex::new(Vec::new());

fn read() -> MutexGuard<'static, Vec<Voiceprint>> {
    READ.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Who has said something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// The user, or anybody as long as it does not know the user's voice.
    Them,
    /// Too short to be sure. It may still be a "stop".
    Perhaps,
    SomebodyElse,
}

/// Reads the voice that was taught.
pub fn load(models: &Models) -> Option<Voiceprint> {
    models
        .database
        .setting::<Vec<f32>>(SETTING)
        .inspect_err(|error| tracing::warn!(%error, "could not read the voice of the user"))
        .ok()
        .flatten()
        .and_then(Voiceprint::new)
}

async fn people(app: &AppHandle) -> std::result::Result<&'static Arc<People>, WakeError> {
    PEOPLE
        .get_or_try_init(|| async {
            let folder = app
                .path()
                .resolve(wake::FOLDER, BaseDirectory::Resource)
                .map_err(|_| WakeError::Files)?;
            tauri::async_runtime::spawn_blocking(move || People::load(&folder).map(Arc::new))
                .await
                .map_err(|_| WakeError::Broken)?
        })
        .await
}

async fn print_of(app: &AppHandle, utterance: &Utterance) -> Option<Voiceprint> {
    let people = people(app)
        .await
        .inspect_err(|error| tracing::warn!(reason = ?error, "cannot tell voices apart"))
        .ok()?;
    let (people, sound) = (Arc::clone(people), utterance.sound());
    tauri::async_runtime::spawn_blocking(move || people.hear(&sound))
        .await
        .ok()
        .flatten()
}

/// They have called it by its name, or it has done what they said. From here on it listens
/// to this voice.
pub async fn attend_to(app: &AppHandle, utterance: &Utterance) {
    let print = if utterance.duration() >= TO_COMPARE {
        print_of(app, utterance).await
    } else {
        None
    };
    let loudness = utterance.loudness();
    change(app, |inner| {
        // It may have fallen asleep since.
        if inner.awake {
            let known = inner.focus.take().and_then(|focus| focus.print);
            inner.focus = Some(Focus {
                loudness,
                print: print.or(known),
            });
        }
    });
}

/// Whether this comes from the room, and not from whoever talks with it.
async fn is_from_the_room(app: &AppHandle, utterance: &Utterance) -> bool {
    let loudness = utterance.loudness();
    let (is_known, is_quiet) = with(app, |inner| {
        let focus = inner.focus.as_ref();
        (
            focus.is_some_and(|focus| focus.print.is_some()),
            focus.is_some_and(|focus| focus.is_somebody_else(loudness, None)),
        )
    });
    if is_quiet || !is_known || utterance.duration() < TO_COMPARE {
        return is_quiet;
    }
    let print = print_of(app, utterance).await;
    with(app, |inner| {
        let focus = inner.focus.as_ref();
        focus.is_some_and(|focus| focus.is_somebody_else(loudness, print.as_ref()))
    })
}

/// Whether the user may have said its name. A name is short, and whoever calls from across the
/// room sounds a little different, so this only keeps out who surely is somebody else.
pub async fn may_have_called(app: &AppHandle, name: &Utterance) -> bool {
    let owner = with(app, |inner| {
        inner.owner.clone().filter(|_| inner.settings.only_me)
    });
    let Some(owner) = owner else {
        return true;
    };
    let Some(print) = print_of(app, name).await else {
        return true;
    };
    let likeness = print.likeness(&owner);
    let is_theirs = likeness >= CALLS;
    tracing::info!(
        is_theirs,
        likeness = f64::from(likeness),
        ms = name.duration().as_millis() as u64,
        "somebody has said the name"
    );
    is_theirs
}

/// Whose voice this is. `ends` says that a "stop" would mean something now.
pub async fn who(app: &AppHandle, utterance: &Utterance, ends: bool) -> Who {
    let owner = with(app, |inner| {
        inner.owner.clone().filter(|_| inner.settings.only_me)
    });
    let Some(owner) = owner else {
        if is_from_the_room(app, utterance).await {
            tracing::info!(
                ms = utterance.duration().as_millis() as u64,
                "left out what came from the room"
            );
            return Who::SomebodyElse;
        }
        return Who::Them;
    };
    let print = print_of(app, utterance).await;
    if print.is_none() && !PEOPLE.initialized() {
        // The user wants nobody else to be heard, and nobody can tell now. The talk key still
        // works.
        let note = super::language(app).another_voice(&super::shortcut(app));
        super::show_note(app, note);
        return Who::SomebodyElse;
    }
    let likeness = print.map(|print| print.likeness(&owner));
    let mut who = judge(likeness, utterance.duration(), ends);
    // Somebody who sounds a little like them, and is much quieter than they were just now.
    if who == Who::Them && likeness.is_none_or(|likeness| likeness < SURELY_THEIRS) {
        let loudness = utterance.loudness();
        let is_far = with(app, |inner| {
            let focus = inner.focus.as_ref();
            focus.is_some_and(|focus| focus.is_somebody_else(loudness, None))
        });
        if is_far {
            who = Who::SomebodyElse;
        }
    }
    tracing::info!(
        ?who,
        likeness = f64::from(likeness.unwrap_or_default()),
        ms = utterance.duration().as_millis() as u64,
        "compared a voice"
    );
    who
}

fn judge(likeness: Option<f32>, length: Duration, ends: bool) -> Who {
    let needed = THEIRS
        .iter()
        .find(|(longest, _)| length < *longest)
        .map_or(1.0, |(_, needed)| *needed);
    if likeness.is_some_and(|likeness| likeness >= needed) {
        Who::Them
    } else if ends && length <= A_COMMAND {
        Who::Perhaps
    } else {
        Who::SomebodyElse
    }
}

/// Listens to one of the sentences that teach it the voice of the user. `sentence` counts
/// from 0. Returns whether that was the last one.
#[tauri::command]
pub async fn teach_voice(app: AppHandle, sentence: usize) -> Result<bool> {
    let told = |words: &str| ModelsError::Told(words.to_owned());
    if sentence == 0 {
        read().clear();
    } else if read().len() != sentence {
        return Err(told("Begin with the first sentence again."));
    }
    // It says nothing meanwhile. And if somebody pauses in the middle, the rest of the sentence
    // must not be taken for a request.
    super::fall_asleep(&app, "it learns a voice");
    let (heard, mut said) = oneshot::channel();
    change(&app, |inner| {
        inner.teacher = Some(heard);
        inner.may_try_again();
    });
    let waited = async {
        commands::wait_until_it_listens(&app).await?;
        timeout(TIME_TO_READ, &mut said).await.map_err(|_| {
            told("It heard nothing. Come closer to the microphone and read the sentence once more.")
        })
    };
    let waited = waited.await;
    change(&app, |inner| inner.teacher = None);
    // Somebody presses the button twice.
    let utterance = waited?.map_err(|_| told("Try again."))?;
    if utterance.duration() < LONG_ENOUGH {
        return Err(told(
            "That was too short. Read the whole sentence in one go.",
        ));
    }
    if let Err(error) = people(&app).await {
        return Err(ModelsError::Told(error.to_string()));
    }
    let print = print_of(&app, &utterance)
        .await
        .ok_or_else(|| told("That was not clear enough. Read the sentence once more."))?;
    let whole = {
        let mut read = read();
        if read
            .iter()
            .any(|before| before.likeness(&print) < ONE_PERSON)
        {
            return Err(told(
                "This sounded like another voice than before. Go to a quieter place, or turn off what is playing, and read it once more.",
            ));
        }
        read.push(print);
        (read.len() == SENTENCES)
            .then(|| Voiceprint::of_all(&read))
            .flatten()
    };
    let Some(whole) = whole else {
        return Ok(false);
    };
    read().clear();
    let numbers = whole.numbers().to_vec();
    blocking(&app, move |models| {
        Ok(models.database.save_setting(SETTING, &numbers)?)
    })
    .await?;
    commands::set(&app, |inner| {
        inner.owner = Some(whole);
        inner.settings.only_me = true;
    })
    .await?;
    Ok(true)
}

#[tauri::command]
pub async fn set_only_me(app: AppHandle, only_me: bool) -> Result<()> {
    commands::set(&app, |inner| inner.settings.only_me = only_me).await
}

#[tauri::command]
pub async fn forget_my_voice(app: AppHandle) -> Result<()> {
    read().clear();
    blocking(&app, |models| {
        Ok(models.database.save_setting(SETTING, &Vec::<f32>::new())?)
    })
    .await?;
    commands::set(&app, |inner| {
        inner.owner = None;
        inner.settings.only_me = false;
    })
    .await
}

impl Inner {
    /// Somebody else has said something. That keeps nobody awake.
    pub(super) fn was_somebody_else(&mut self) {
        self.last_sign = self.sign_before;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_voice_of_the_user_counts() {
        let ms = Duration::from_millis;
        for (likeness, length, ends, who) in [
            (Some(0.7), ms(3000), false, Who::Them),
            (Some(0.1), ms(3000), false, Who::SomebodyElse),
            // A television goes on for longer than a command.
            (Some(0.1), ms(3000), true, Who::SomebodyElse),
            (Some(0.1), ms(700), true, Who::Perhaps),
            (Some(0.1), ms(700), false, Who::SomebodyElse),
            // It was too short for the model.
            (None, ms(400), true, Who::Perhaps),
            (None, ms(400), false, Who::SomebodyElse),
        ] {
            assert_eq!(
                judge(likeness, length, ends),
                who,
                "{likeness:?} {length:?}"
            );
        }
    }

    #[test]
    fn a_short_sentence_needs_less() {
        assert!(THEIRS.is_sorted_by(|one, other| one.0 < other.0 && one.1 <= other.1));
    }

    /// Everything that the microphone would report as speech.
    fn found_in(sound: &[f32]) -> Vec<Utterance> {
        let mut detector = sky_voice::Detector::default();
        let mut found = Vec::new();
        for piece in sound.chunks(320) {
            detector.hear(piece, &mut |event| {
                if let sky_voice::Heard::Spoke(utterance) = event {
                    found.push(utterance);
                }
            });
        }
        found
    }

    const TEN_MINUTES: usize = 600 * sky_voice::RATE as usize;

    /// The rush of a fan: noise of which the low part is the loudest, and that comes and goes.
    fn fan(loudness: f32) -> impl Iterator<Item = f32> {
        let (mut seed, mut low) = (1_u32, 0.0_f32);
        (0..).map(move |index: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (seed >> 16) as f32 / 32_768.0 - 1.0;
            low += (white - low) * 0.08;
            let turns = index as f32 / sky_voice::RATE as f32 * 1.7;
            low * loudness * (1.0 + 0.2 * turns.sin())
        })
    }

    #[test]
    fn ten_minutes_of_silence_or_a_fan_reach_nobody() {
        assert!(found_in(&vec![0.0; TEN_MINUTES]).is_empty());
        for loudness in [0.02, 0.3] {
            let sound: Vec<f32> = fan(loudness).take(TEN_MINUTES).collect();
            let sent = found_in(&sound).into_iter().filter(Utterance::is_clear);
            assert_eq!(sent.count(), 0, "{loudness}");
        }
    }

    /// `SKY_ROOM` is a folder with recordings of one channel with 16-bit samples at 16 kHz,
    /// without a header: `me-1.pcm` to `me-3.pcm` teach it a voice, `me.pcm` is the same person
    /// with commands, and `television.pcm` is somebody else who goes on for ten minutes.
    #[test]
    #[ignore = "needs recordings"]
    #[allow(clippy::print_stdout)]
    fn ten_minutes_of_a_television_reach_nobody() {
        let folder = std::path::PathBuf::from(std::env::var("SKY_ROOM").unwrap());
        let read = |name: &str| -> Vec<f32> {
            let bytes = std::fs::read(folder.join(name)).unwrap();
            let (samples, _) = bytes.as_chunks::<2>();
            let samples = samples.iter().map(|it| i16::from_le_bytes(*it));
            samples.map(|it| f32::from(it) / 32_768.0).collect()
        };
        let model = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../crates/wake/model");
        let people = People::load(std::path::Path::new(model)).unwrap();
        let taught: Vec<Voiceprint> = (1..=3)
            .map(|number| people.hear(&read(&format!("me-{number}.pcm"))).unwrap())
            .collect();
        let owner = Voiceprint::of_all(&taught).unwrap();
        // A quarter as loud as somebody at the microphone, and as loud.
        for (name, loudness) in [
            ("television.pcm", 0.25),
            ("television.pcm", 1.0),
            ("me.pcm", 1.0),
        ] {
            let sound: Vec<f32> = read(name).iter().map(|it| it * loudness).collect();
            let found = found_in(&sound);
            let all = found.len();
            let theirs = found.iter().filter(|it| it.is_clear()).filter(|it| {
                let likeness = people.hear(&it.sound()).map(|it| it.likeness(&owner));
                judge(likeness, it.duration(), false) == Who::Them
            });
            let theirs = theirs.count();
            let minutes = sound.len() as f32 / sky_voice::RATE as f32 / 60.0;
            println!(
                "{name} at {loudness}: {minutes:.1} minutes, {all} sentences, {theirs} taken for the user"
            );
            if name == "me.pcm" {
                assert!(theirs * 10 >= all * 8, "{theirs} of {all}");
            } else {
                assert_eq!(theirs, 0);
            }
        }
    }
}
