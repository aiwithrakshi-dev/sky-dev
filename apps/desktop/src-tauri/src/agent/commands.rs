//! What the panel may ask for.

use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::{
    Current, ready,
    view::{self, View},
};
use crate::{
    models::{ModelsError, blocking},
    preferences::{ModeName, Preferences},
};

const LONGEST_REQUEST: usize = 4000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelStatus {
    task: View,
    /// What is missing before the first task, in words for the user.
    missing: Option<String>,
    /// Who gets the screen, if the user has not agreed to that yet.
    consent_for: Vec<&'static str>,
    #[serde(flatten)]
    preferences: Preferences,
}

#[tauri::command]
pub async fn panel_status(app: AppHandle) -> Result<PanelStatus, ModelsError> {
    let task = view::current(&app);
    blocking(&app, |models| {
        let (missing, consent_for) = match ready(models) {
            Err(ModelsError::Told(missing)) => (Some(missing), Vec::new()),
            Err(error) => return Err(error),
            Ok(ready) => {
                let providers = ready.providers();
                let names = if models.has_consent(&providers)? {
                    Vec::new()
                } else {
                    providers.iter().map(|provider| provider.name()).collect()
                };
                (None, names)
            }
        };
        Ok(PanelStatus {
            task,
            missing,
            consent_for,
            preferences: Preferences::load(models)?,
        })
    })
    .await
}

/// The user read what is sent, and to whom.
#[tauri::command]
pub async fn agree(app: AppHandle) -> Result<(), ModelsError> {
    blocking(&app, |models| {
        models.save_consent(&ready(models)?.providers())
    })
    .await
}

#[tauri::command]
pub async fn start_task(app: AppHandle, text: String, mode: ModeName) -> Result<(), ModelsError> {
    super::start(&app, checked(&text)?, mode).await
}

/// Changes the running task.
#[tauri::command]
pub async fn tell_task(app: AppHandle, text: String) -> Result<(), ModelsError> {
    let text = checked(&text)?;
    let task = app
        .state::<Current>()
        .task()
        .ok_or_else(|| ModelsError::Told("That task has already ended.".to_owned()))?;
    task.session.instruct(text);
    task.resume(&app);
    Ok(())
}

/// Answers a question or a request for permission. `None` means no.
#[tauri::command]
pub async fn answer(app: AppHandle, id: u64, text: Option<String>) {
    if let Some(task) = app.state::<Current>().task() {
        task.person.receive(id, text);
        task.resume(&app);
    }
}

#[tauri::command]
pub async fn continue_task(app: AppHandle) {
    if let Some(task) = app.state::<Current>().task() {
        task.resume(&app);
    }
}

/// Until the user presses Play.
#[tauri::command]
pub async fn pause_task(app: AppHandle) {
    if let Some(task) = app.state::<Current>().task() {
        task.pause(&app);
    }
}

#[tauri::command]
pub async fn stop_task(app: AppHandle) {
    super::stop(&app);
}

fn checked(text: &str) -> Result<String, ModelsError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ModelsError::Told("Say what you want done.".to_owned()));
    }
    if text.chars().count() > LONGEST_REQUEST {
        return Err(ModelsError::Told(format!(
            "That is too long. Use at most {LONGEST_REQUEST} characters."
        )));
    }
    Ok(text.to_owned())
}
