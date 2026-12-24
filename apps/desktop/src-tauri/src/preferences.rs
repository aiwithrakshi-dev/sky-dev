//! How the user wants Sky-Dev to work.

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::models::{Models, Result, blocking};

const SETTING: &str = "preferences";

/// What Sky-Dev may do during a task.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModeName {
    /// Only shows what it would do.
    #[default]
    Preview,
    /// Works in one window, without the pointer and keyboard.
    Background,
    /// Uses the mouse and keyboard.
    Control,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    /// Off until the user turns it on.
    pub control_allowed: bool,
    /// The one used last.
    pub mode: ModeName,
}

impl Preferences {
    pub fn load(models: &Models) -> Result<Self> {
        let mut preferences: Self = models.database.setting(SETTING)?.unwrap_or_default();
        if preferences.mode == ModeName::Control && !preferences.control_allowed {
            preferences.mode = ModeName::Preview;
        }
        Ok(preferences)
    }

    pub fn save(&self, models: &Models) -> Result<()> {
        Ok(models.database.save_setting(SETTING, self)?)
    }
}

#[tauri::command]
pub async fn preferences(app: AppHandle) -> Result<Preferences> {
    blocking(&app, Preferences::load).await
}

/// The switch in the settings for the mouse and keyboard.
#[tauri::command]
pub async fn allow_control(app: AppHandle, allowed: bool) -> Result<()> {
    blocking(&app, move |models| {
        // Whoever turns it on wants to use it.
        let mode = if allowed {
            ModeName::Control
        } else {
            Preferences::load(models)?.mode
        };
        Preferences {
            control_allowed: allowed,
            mode,
        }
        .save(models)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::{ModeName, Preferences};

    #[test]
    fn nothing_is_allowed_by_default() {
        let fresh: Preferences = serde_json::from_str("{}").unwrap();
        assert!(!fresh.control_allowed);
        assert_eq!(fresh.mode, ModeName::Preview);
    }
}
