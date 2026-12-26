//! Listening for the name, on this computer only. The model for that comes with the app.

use std::sync::Arc;

use sky_core::Language;
use sky_voice::Spotters;
use sky_wake::{Wake, WakeError};
use tauri::{AppHandle, Manager, path::BaseDirectory};
use tokio::sync::OnceCell;

use super::{names, with};
use crate::models::ModelsError;

/// Where the model is among the files of the app.
const FOLDER: &str = "wake";

/// It takes a moment to load, and is the same for every name.
static WAKE: OnceCell<Arc<Wake>> = OnceCell::const_new();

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

/// Whether a name is good for being called. The error says what to change about it.
pub fn check(name: &str) -> Result<(), ModelsError> {
    Wake::check(name).map_err(|error| ModelsError::Told(error.to_string()))
}

pub async fn ears(app: &AppHandle) -> Ears {
    let (name, language) = with(app, |inner| (inner.settings.name.clone(), inner.language));
    let made = async {
        let wake = Arc::clone(wake(app).await?);
        let ears = tauri::async_runtime::spawn_blocking(move || made_for(&wake, &name, language));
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

fn made_for(wake: &Arc<Wake>, name: &str, language: Language) -> Ears {
    let mut words = ways_to_call(name);
    let mut problem = None;
    let name = if words.is_empty() {
        None
    } else {
        wake.listen_for(&words)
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
        .listen_for(&words)
        .inspect_err(|error| tracing::warn!(reason = ?error, "cannot listen while speaking"))
        .ok();
    Ears {
        spotters: Spotters { name, over },
        words,
        names,
        problem,
    }
}

/// The name as the user has typed it. Whoever calls it "Hey Jarvis" may also say "Open
/// Jarvis".
fn ways_to_call(name: &str) -> Vec<String> {
    let whole = (!name.is_empty()).then(|| name.to_owned());
    let opened = names::without_greeting(name)
        .filter(|bare| bare.is_ascii())
        .map(|bare| format!("open {bare}"));
    whole.into_iter().chain(opened).collect()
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
    fn a_name_with_a_greeting_can_also_be_opened() {
        for (name, ways) in [
            ("Hey Jarvis", &["Hey Jarvis", "open Jarvis"][..]),
            ("Jarvis", &["Jarvis"]),
            ("जार्विस", &["जार्विस"]),
            ("हे जार्विस", &["हे जार्विस"]),
            ("", &[]),
        ] {
            assert_eq!(ways_to_call(name), ways, "{name}");
        }
    }
}
