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
    (Duration::from_millis(1300), 0.33),
    (Duration::from_millis(2200), 0.37),
    (Duration::MAX, 0.40),
];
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
    // If the model does not work, it is better to hear everybody than nobody.
    if print.is_none() && !PEOPLE.initialized() {
        return Who::Them;
    }
    let likeness = print.map(|print| print.likeness(&owner));
    let who = judge(likeness, utterance.duration(), ends);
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
        inner.refused = false;
        inner.view.problem = None;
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
}
