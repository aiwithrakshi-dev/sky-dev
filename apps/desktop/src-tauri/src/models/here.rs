//! Turning speech into text on this computer: the models for it, and which
//! one the user chose.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sky_whisper::WhisperError;
use tauri::{AppHandle, Manager};

use super::{Models, ModelsError, Result, blocking, never};
use crate::voice;

/// What the user chose for this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpeechHere {
    /// The model that turns speech into text. `None` leaves that to the
    /// Transcriber of a provider.
    pub model: Option<String>,
    /// What the user speaks, such as "en". `None` if the model has to find it
    /// out each time.
    pub language: Option<String>,
}

impl Default for SpeechHere {
    fn default() -> Self {
        Self {
            model: None,
            language: Some("en".to_owned()),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechHereStatus {
    /// Why this computer cannot do it, if it cannot.
    problem: Option<String>,
    models: Vec<SpeechModel>,
    languages: Vec<SpeechLanguage>,
    #[serde(flatten)]
    chosen: SpeechHere,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SpeechModel {
    id: &'static str,
    name: &'static str,
    about: &'static str,
    bytes: u64,
    downloaded: bool,
    /// How many of the bytes have arrived, while it is being downloaded.
    received: Option<u64>,
    /// How many are there of a download that was not completed.
    kept: u64,
}

#[derive(Debug, Serialize)]
struct SpeechLanguage {
    code: &'static str,
    name: String,
}

impl From<WhisperError> for ModelsError {
    fn from(error: WhisperError) -> Self {
        Self::Told(error.to_string())
    }
}

/// The page also asks this again and again while a model is downloaded.
#[tauri::command]
pub async fn speech_here(app: AppHandle) -> Result<SpeechHereStatus> {
    blocking(&app, |models| {
        let whisper = &models.whisper;
        let problem = sky_whisper::check().err().map(|error| error.to_string());
        let progress = whisper.progress();
        Ok(SpeechHereStatus {
            models: whisper
                .models()
                .iter()
                .map(|model| SpeechModel {
                    id: model.id,
                    name: model.name,
                    about: model.about,
                    bytes: model.bytes,
                    downloaded: whisper.has(model),
                    received: progress
                        .filter(|progress| progress.model == model.id)
                        .map(|progress| progress.received),
                    kept: whisper.kept(model),
                })
                .collect(),
            languages: sky_whisper::languages()
                .into_iter()
                .map(|language| SpeechLanguage {
                    code: language.code,
                    name: language.name,
                })
                .collect(),
            problem,
            chosen: models.settings()?.speech_here,
        })
    })
    .await
}

/// Downloads a model and uses it from then on. Returns what to tell the user.
#[tauri::command]
pub async fn download_speech_model(app: AppHandle, model: String) -> Result<String> {
    sky_whisper::check()?;
    let whisper = Arc::clone(&app.state::<Models>().whisper);
    let model = whisper.find(&model).ok_or_else(unknown)?;
    match whisper.download(model).await {
        Ok(()) => {}
        Err(WhisperError::Cancelled) => return Ok("The download was cancelled.".to_owned()),
        Err(error) => return Err(error.into()),
    }
    choose(&app, Some(model.id.to_owned())).await?;
    Ok(format!(
        "{} is ready. From now on, what you say is turned into text on this computer.",
        model.name
    ))
}

#[tauri::command]
pub async fn cancel_speech_download(app: AppHandle) {
    app.state::<Models>().whisper.cancel_download();
}

#[tauri::command]
pub async fn remove_speech_model(app: AppHandle, model: String) -> Result<()> {
    let model = app
        .state::<Models>()
        .whisper
        .find(&model)
        .ok_or_else(unknown)?;
    blocking(&app, move |models| {
        models.change(|settings| {
            if settings.speech_here.model.as_deref() == Some(model.id) {
                settings.speech_here.model = None;
            }
        })
    })
    .await?;
    voice::listener_changed(&app);
    // This waits until the model is done with what it is doing.
    blocking(&app, move |models| Ok(models.whisper.remove(model)?)).await
}

/// `None` leaves it to the Transcriber of a provider again.
#[tauri::command]
pub async fn use_speech_model(app: AppHandle, model: Option<String>) -> Result<()> {
    choose(&app, model).await
}

async fn choose(app: &AppHandle, model: Option<String>) -> Result<()> {
    blocking(app, move |models| {
        if let Some(id) = &model {
            sky_whisper::check()?;
            let whisper = &models.whisper;
            whisper
                .find(id)
                .filter(|model| whisper.has(model))
                .ok_or(WhisperError::NotDownloaded)?;
        }
        models.change(|settings| settings.speech_here.model = model)
    })
    .await?;
    voice::listener_changed(app);
    Ok(())
}

#[tauri::command]
pub async fn set_speech_language(app: AppHandle, language: Option<String>) -> Result<()> {
    blocking(&app, move |models| {
        if let Some(code) = &language
            && !sky_whisper::languages()
                .iter()
                .any(|known| known.code == code)
        {
            return Err(ModelsError::Told(
                "Choose a language from the list.".to_owned(),
            ));
        }
        models.change(|settings| settings.speech_here.language = language)
    })
    .await?;
    voice::listener_changed(&app);
    Ok(())
}

/// Lets the chosen model listen to a tone. That takes as long as a short
/// sentence, so it also shows how fast this computer is.
#[tauri::command]
pub async fn test_speech_model(app: AppHandle) -> Result<String> {
    let listener = blocking(&app, Models::listener_here)
        .await?
        .ok_or_else(|| ModelsError::Told("Choose a speech model first.".to_owned()))?;
    // Loading it from the disk is not what the user wants to know about.
    listener.prepare().await;
    let transcript = listener
        .listen(&sky_voice::test_sound(), &never())
        .await
        .map_err(|error| ModelsError::Told(listener.explain(&error)))?;
    listener.log_speed("speech test", transcript.timing);
    Ok(format!(
        "It works. Turning a short sentence into text takes about {:.1} seconds on this computer.",
        transcript.timing.total.as_secs_f64()
    ))
}

fn unknown() -> ModelsError {
    ModelsError::Told("Sky-Dev does not know this speech model. Choose another one.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_chosen_until_the_user_does_it() {
        let fresh: SpeechHere = serde_json::from_str("{}").unwrap();
        assert_eq!(fresh, SpeechHere::default());
        assert_eq!(fresh.model, None);
        assert_eq!(fresh.language.as_deref(), Some("en"));
        // Finding out the language is a choice, too.
        let any: SpeechHere = serde_json::from_str(r#"{"language":null}"#).unwrap();
        assert_eq!(any.language, None);
    }
}
