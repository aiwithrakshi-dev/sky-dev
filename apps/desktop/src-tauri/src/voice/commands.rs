//! What the panel and the settings may ask for about listening.

use serde::Serialize;
use tauri::AppHandle;

use super::{VoiceSettings, change, shortcut, with};
use crate::{
    agent,
    models::{ModelsError, blocking},
};

/// What the settings show about talking to Sky-Dev.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    #[serde(flatten)]
    settings: VoiceSettings,
    /// The talk shortcut as it is printed on a keyboard.
    shortcut_name: String,
    /// This system names a key by what the keyboard layout prints on it, and
    /// not by where it is. The settings read a press accordingly.
    keys_by_label: bool,
    /// Why the talk shortcut does not work, if it does not.
    shortcut_problem: Option<String>,
}

/// The microphone button.
#[tauri::command]
pub async fn listen(app: AppHandle) {
    let working = agent::is_running(&app);
    change(&app, |inner| {
        inner.refused = false;
        inner.asked = true;
        if working {
            inner.for_task = true;
        } else {
            inner.by_user = true;
        }
    });
}

/// The microphone button, pressed again. It also puts away what the bar
/// said about listening.
#[tauri::command]
pub async fn stop_listening(app: AppHandle) {
    with(&app, super::Inner::put_away);
    super::stop(&app);
}

/// The bar's button that ends what Sky-Dev is saying.
#[tauri::command]
pub async fn stop_speaking(app: AppHandle) {
    super::hush(&app);
}

#[tauri::command]
pub async fn voice_status(app: AppHandle) -> VoiceStatus {
    with(&app, |inner| VoiceStatus {
        settings: inner.settings.clone(),
        shortcut_name: shortcut::name(&inner.settings.shortcut),
        keys_by_label: shortcut::KEYS_BY_LABEL,
        shortcut_problem: inner.shortcut_problem.clone(),
    })
}

#[tauri::command]
pub async fn set_voice_options(
    app: AppHandle,
    on_open: bool,
    while_working: bool,
    speaks: bool,
) -> Result<(), ModelsError> {
    let settings = with(&app, |inner| {
        inner.settings.on_open = on_open;
        inner.settings.while_working = while_working;
        inner.settings.speaks = speaks;
        inner.settings.clone()
    });
    blocking(&app, move |models| settings.save(models)).await?;
    // They hold for what is going on right now, too.
    change(&app, |inner| {
        if !while_working {
            inner.for_task = false;
            // Nor once the task goes on.
            inner.paused = false;
        }
        if !speaks {
            inner.hush();
        }
    });
    Ok(())
}

/// Makes other keys the talk shortcut. The error says why they cannot be.
#[tauri::command]
pub async fn set_talk_shortcut(app: AppHandle, shortcut: String) -> Result<(), ModelsError> {
    let keys = shortcut::checked(&shortcut).map_err(ModelsError::Told)?;
    shortcut::replace(&app, &keys).map_err(ModelsError::Told)?;
    let settings = with(&app, |inner| {
        inner.settings.shortcut = keys;
        inner.shortcut_problem = None;
        inner.settings.clone()
    });
    blocking(&app, move |models| settings.save(models)).await
}

/// While the settings wait for new keys, the old ones must not start
/// listening.
#[tauri::command]
pub async fn hold_talk_shortcut(app: AppHandle, held: bool) {
    if held {
        shortcut::suspend(&app);
    } else {
        shortcut::resume(&app);
    }
}
