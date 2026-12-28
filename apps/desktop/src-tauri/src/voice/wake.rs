//! Listening for the name, on this computer only. The model for that comes with the app.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sky_core::Language;
use sky_voice::{Spotters, Utterance};
use sky_wake::{Wake, WakeError};
use tauri::{AppHandle, Manager, path::BaseDirectory};
use tokio::sync::OnceCell;

use super::{names, with};
use crate::models::ModelsError;

/// Where the model is among the files of the app.
pub(super) const FOLDER: &str = "wake";

/// It takes a moment to load, and is the same for every name.
static WAKE: OnceCell<Arc<Wake>> = OnceCell::const_new();

/// How easily it hears its name. These words are saved, and in ipc.ts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ear {
    Strict,
    #[default]
    Normal,
    Keen,
}

impl From<Ear> for sky_wake::Ear {
    fn from(ear: Ear) -> Self {
        match ear {
            Ear::Strict => Self::Strict,
            Ear::Normal => Self::Normal,
            Ear::Keen => Self::Keen,
        }
    }
}

/// What the microphone needs to find a few words by itself.
#[derive(Default)]
pub struct Ears {
    pub spotters: Spotters,
    pub words: Vec<String>,
    /// How many of the words, counted from the first, are its name. The others end what
    /// it is saying.
    pub names: usize,
    /// Why it cannot hear its name, if it cannot.
    pub problem: Option<String>,
}

/// The name that it can be called by. One that is too short to be told from other speech
/// gets a "Hey" before it. The error says what to change about any other.
pub fn callable(name: &str) -> Result<String, ModelsError> {
    let callable = match Wake::check(name) {
        Err(WakeError::TooShort) if names::without_greeting(name).is_none() => {
            let longer = with_hey(name);
            Wake::check(&longer).map(|()| longer)
        }
        checked => checked.map(|()| name.to_owned()),
    };
    callable.map_err(|error| ModelsError::Told(error.to_string()))
}

/// What to say to open it. It also hears a name by itself, but not as surely. Nothing if
/// it has no name.
pub fn to_call(name: &str) -> String {
    match names::without_greeting(name) {
        _ if name.is_empty() => String::new(),
        Some(_) => name.to_owned(),
        None => with_hey(name),
    }
}

/// "Hey" before a name, in the letters of the name.
fn with_hey(name: &str) -> String {
    let hey = match name.chars().find(|letter| letter.is_alphabetic()) {
        Some('\u{900}'..='\u{97F}') => "हे",
        Some('\u{C80}'..='\u{CFF}') => "ಹೇ",
        _ => "Hey",
    };
    format!("{hey} {name}")
}

pub async fn ears(app: &AppHandle) -> Ears {
    let (name, ear, language) = with(app, |inner| {
        let settings = &inner.settings;
        (settings.name.clone(), settings.ear, inner.language)
    });
    let made = async {
        let wake = Arc::clone(wake(app).await?);
        let ears =
            tauri::async_runtime::spawn_blocking(move || made_for(&wake, &name, ear, language));
        ears.await.map_err(|error| {
            tracing::error!(%error, "getting ready to hear the name was interrupted");
            WakeError::Broken
        })
    };
    made.await.unwrap_or_else(|error| {
        tracing::warn!(reason = ?error, "cannot listen for the name");
        Ears {
            problem: Some(error.to_string()),
            ..Ears::default()
        }
    })
}

async fn wake(app: &AppHandle) -> Result<&'static Arc<Wake>, WakeError> {
    WAKE.get_or_try_init(|| async {
        let folder = app
            .path()
            .resolve(FOLDER, BaseDirectory::Resource)
            .map_err(|_| WakeError::Files)?;
        let loaded = tauri::async_runtime::spawn_blocking(move || Wake::load(&folder));
        let wake = loaded.await.map_err(|error| {
            tracing::error!(%error, "loading what hears the name was interrupted");
            WakeError::Broken
        })??;
        Ok(Arc::new(wake))
    })
    .await
}

fn made_for(wake: &Arc<Wake>, name: &str, ear: Ear, language: Language) -> Ears {
    let mut words = ways_to_call(name);
    let mut problem = None;
    let name = if words.is_empty() {
        None
    } else {
        wake.listen_for(&words, ear.into())
            .inspect_err(|error| problem = Some(error.to_string()))
            .ok()
    };
    if name.is_none() {
        words.clear();
    }
    let names = words.len();
    words.extend(enough(language).iter().map(|&word| word.to_owned()));
    // Without this, only a click or the talk key ends what it is saying.
    let over = wake
        .listen_for(&words, sky_wake::Ear::Normal)
        .inspect_err(|error| tracing::warn!(reason = ?error, "cannot listen while speaking"))
        .ok();
    Ears {
        spotters: Spotters { name, over },
        words,
        names,
        problem,
    }
}

/// Whether its name is in this without any doubt.
pub async fn is_clearly_called(app: &AppHandle, sound: &Utterance) -> bool {
    let name = with(app, |inner| inner.settings.name.clone());
    is_said_in(app, sound, ways_to_call(&name), &[sky_wake::Ear::Strict]).await
}

/// Whether somebody has said a word that ends what goes on, such as "stop". Found on this
/// computer, for a voice that nobody else is to hear. It finds "stop it" and "stop, stop" more
/// often than a single "stop", which is over too soon.
pub async fn hears_a_stop(app: &AppHandle, utterance: &Utterance) -> bool {
    let words = enough(super::language(app));
    let words = words.iter().map(|&it| it.to_owned()).collect();
    // Each of them finds some that the other does not.
    const EARS: &[sky_wake::Ear] = &[sky_wake::Ear::Keen, sky_wake::Ear::Normal];
    is_said_in(app, utterance, words, EARS).await
}

async fn is_said_in(
    app: &AppHandle,
    utterance: &Utterance,
    words: Vec<String>,
    ears: &'static [sky_wake::Ear],
) -> bool {
    let wake = match wake(app).await {
        Ok(wake) => Arc::clone(wake),
        Err(error) => {
            tracing::warn!(reason = ?error, "cannot look for a word");
            return false;
        }
    };
    // It takes a moment of quiet to be sure that a word is over.
    let mut sound = utterance.sound();
    sound.resize(sound.len() + sky_voice::RATE as usize / 2, 0.0);
    let looked = tauri::async_runtime::spawn_blocking(move || {
        for ear in ears {
            if wake.listen_for(&words, *ear)?.hear(&sound).is_some() {
                return Ok(true);
            }
        }
        Ok::<_, WakeError>(false)
    });
    matches!(looked.await, Ok(Ok(true)))
}

/// The name as the user has typed it. "Open" works before each, and "Hey" before one
/// that has none: a single word is much harder to find than two.
fn ways_to_call(name: &str) -> Vec<String> {
    if name.is_empty() {
        return Vec::new();
    }
    let bare = names::without_greeting(name);
    let greeted = bare.is_none().then(|| to_call(name));
    let bare = bare.unwrap_or(name);
    let opened = bare.is_ascii().then(|| format!("open {bare}"));
    let whole = [name.to_owned()].into_iter();
    whole.chain(greeted).chain(opened).collect()
}

/// What ends whatever Sky-Dev is saying.
const fn enough(language: Language) -> &'static [&'static str] {
    match language {
        Language::English => &["stop", "be quiet", "stop talking"],
        Language::Hindi => &["रुको", "बस करो", "चुप हो जाओ", "stop"],
        Language::Kannada => &["ನಿಲ್ಲಿಸು", "ಸಾಕು", "ಸುಮ್ಮನಿರು", "stop"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_can_be_called_in_more_ways_than_one() {
        for (name, ways) in [
            ("Hey Jarvis", &["Hey Jarvis", "open Jarvis"][..]),
            ("Jarvis", &["Jarvis", "Hey Jarvis", "open Jarvis"]),
            ("जार्विस", &["जार्विस", "हे जार्विस"]),
            ("हे जार्विस", &["हे जार्विस"]),
            ("ಜಾರ್ವಿಸ್", &["ಜಾರ್ವಿಸ್", "ಹೇ ಜಾರ್ವಿಸ್"]),
            ("", &[]),
        ] {
            assert_eq!(ways_to_call(name), ways, "{name}");
        }
    }

    #[test]
    fn a_name_is_called_with_a_greeting() {
        for (name, call) in [
            ("Hey Jarvis", "Hey Jarvis"),
            ("Nexus", "Hey Nexus"),
            ("जार्विस", "हे जार्विस"),
            ("ಹೇ ಜಾರ್ವಿಸ್", "ಹೇ ಜಾರ್ವಿಸ್"),
            ("", ""),
        ] {
            assert_eq!(to_call(name), call);
        }
    }

    #[test]
    fn a_short_name_gets_a_greeting() {
        for (typed, callable) in [
            ("Jarvis", Some("Jarvis")),
            ("Hey Jarvis", Some("Hey Jarvis")),
            ("Veda", Some("Hey Veda")),
            ("राजू", Some("हे राजू")),
            ("ರಾಜು", Some("ಹೇ ರಾಜು")),
            // Not even that helps.
            ("Jo", None),
            ("Hey Jo", None),
            ("stop", None),
            ("", None),
        ] {
            assert_eq!(super::callable(typed).ok().as_deref(), callable, "{typed}");
        }
    }
}
