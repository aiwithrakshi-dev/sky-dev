//! How the user wants Sky-Dev to work.

use serde::{Deserialize, Serialize};
use sky_core::Caution;
use tauri::AppHandle;

use crate::models::{Models, Result, blocking};

const SETTING: &str = "preferences";

/// How Sky-Dev works on a task.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    /// The one permission the user gives: Sky-Dev may see the screen, send
    /// what it sees to the chosen provider, and use the mouse and keyboard.
    #[serde(alias = "controlAllowed")]
    pub allowed: bool,
    /// The one used last.
    pub mode: ModeName,
    /// When to ask before a step.
    pub caution: Caution,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            allowed: false,
            mode: ModeName::default(),
            caution: Caution::Dangerous,
        }
    }
}

impl Preferences {
    pub fn load(models: &Models) -> Result<Self> {
        Ok(models.database.setting(SETTING)?.unwrap_or_default())
    }

    pub fn save(&self, models: &Models) -> Result<()> {
        Ok(models.database.save_setting(SETTING, self)?)
    }

    /// Gives or takes back the one permission.
    pub fn allow(models: &Models, allowed: bool) -> Result<()> {
        let before = Self::load(models)?;
        Self {
            allowed,
            // Whoever allows it wants Sky-Dev to act.
            mode: if allowed {
                ModeName::Control
            } else {
                before.mode
            },
            ..before
        }
        .save(models)
    }
}

#[tauri::command]
pub async fn preferences(app: AppHandle) -> Result<Preferences> {
    blocking(&app, Preferences::load).await
}

/// The switch in the settings for the one permission.
#[tauri::command]
pub async fn allow_control(app: AppHandle, allowed: bool) -> Result<()> {
    blocking(&app, move |models| Preferences::allow(models, allowed)).await
}

#[tauri::command]
pub async fn set_caution(app: AppHandle, caution: Caution) -> Result<()> {
    blocking(&app, move |models| {
        Preferences {
            caution,
            ..Preferences::load(models)?
        }
        .save(models)
    })
    .await
}

#[cfg(test)]
mod tests {
    use sky_core::Caution;

    use super::{ModeName, Preferences};

    #[test]
    fn nothing_is_allowed_by_default() {
        let fresh: Preferences = serde_json::from_str("{}").unwrap();
        assert!(!fresh.allowed);
        assert_eq!(fresh.mode, ModeName::Preview);
        assert_eq!(fresh.caution, Caution::Dangerous);
    }

    #[test]
    fn choices_from_older_versions_are_kept() {
        let old = r#"{"controlAllowed":true,"mode":"control"}"#;
        let preferences: Preferences = serde_json::from_str(old).unwrap();
        assert!(preferences.allowed);
        assert_eq!(preferences.mode, ModeName::Control);
        let saved = serde_json::to_string(&preferences).unwrap();
        assert_eq!(
            saved,
            r#"{"allowed":true,"mode":"control","caution":"dangerous"}"#
        );
    }
}
