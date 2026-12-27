//! How the user wants Sky-Dev to work.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};
use sky_core::{Caution, Language, Pace, is_a_bare_secret};
use sky_platform::{Sight, app_known_as, app_name, set_sight};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    agent,
    models::{Models, ModelsError, Result, blocking},
    platform::System,
    voice,
};

const SETTING: &str = "preferences";
/// Sky-Dev was started by the system, and not by the user.
pub const AT_LOGIN: &str = "--at-login";
const LONGEST_INSTRUCTIONS: usize = 2000;
const STEPS: RangeInclusive<u32> = 5..=200;
const MINUTES: RangeInclusive<u32> = 1..=120;
/// The longer side of a picture, in pixels.
const PICTURES: [u32; 4] = [1024, 1280, 1568, 1920];
/// A budget for a day, in cents.
const BUDGETS: RangeInclusive<u64> = 10..=100_000;

/// How Sky-Dev works on a task.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModeName {
    /// Only shows what it would do.
    #[default]
    Preview,
    /// Shows the user how to do it themselves, step by step.
    Guide,
    /// Works in one window, without the pointer and keyboard.
    Background,
    /// Uses the mouse and keyboard.
    Control,
}

/// An app as the system knows it, and as people do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownApp {
    pub id: String,
    pub name: String,
}

/// What the user can set about the work itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choices {
    /// The one language in which Sky-Dev hears, thinks and speaks.
    pub language: Language,
    /// What the user always wants, in their own words.
    pub instructions: String,
    pub pace: Pace,
    pub most_steps: u32,
    pub most_minutes: u32,
    /// The longer side of the pictures that a model gets, in pixels.
    pub picture_size: u32,
    /// Sky-Dev never sees these. Password managers are always left out as well.
    pub hidden_apps: Vec<KnownApp>,
    /// Private mode: Sky-Dev sees nothing but this app.
    pub only_app: Option<KnownApp>,
    pub keeps_history: bool,
    /// Learns from talks and tasks, and uses what it has learned.
    pub learns: bool,
    /// Keeps the pictures of each task, for finding mistakes.
    pub keeps_pictures: bool,
    /// For a day.
    pub budget_cents: Option<u64>,
    /// Asks GitHub once a day whether there is a newer version.
    pub looks_for_updates: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            language: Language::default(),
            instructions: String::new(),
            pace: Pace::default(),
            most_steps: 40,
            most_minutes: 10,
            picture_size: 1280,
            hidden_apps: Vec::new(),
            only_app: None,
            keeps_history: true,
            learns: true,
            keeps_pictures: false,
            budget_cents: None,
            looks_for_updates: true,
        }
    }
}

impl Choices {
    /// The same with everything in its range. The error says what is wrong.
    fn checked(mut self) -> Result<Self> {
        let text = self.instructions.trim();
        if text.lines().any(is_a_bare_secret) {
            return Err(ModelsError::Told(
                "A line in your instructions looks like a password or a code. Take it out: they are sent to your AI provider with every task.".to_owned(),
            ));
        }
        self.instructions = text.chars().take(LONGEST_INSTRUCTIONS).collect();
        self.most_steps = self.most_steps.clamp(*STEPS.start(), *STEPS.end());
        self.most_minutes = self.most_minutes.clamp(*MINUTES.start(), *MINUTES.end());
        let wanted = self.picture_size;
        self.picture_size = PICTURES
            .into_iter()
            .min_by_key(|size| size.abs_diff(wanted))
            .unwrap_or(wanted);
        self.only_app = self.only_app.and_then(KnownApp::checked);
        let mut hidden: Vec<KnownApp> = Vec::new();
        for app in self.hidden_apps.into_iter().filter_map(KnownApp::checked) {
            // The old and the new Outlook are one app to people.
            if !hidden.iter().any(|known| known.is_same(&app)) {
                hidden.push(app);
            }
        }
        self.hidden_apps = hidden;
        let within = |cents: u64| cents.clamp(*BUDGETS.start(), *BUDGETS.end());
        self.budget_cents = self.budget_cents.map(within);
        Ok(self)
    }

    fn sight(&self) -> Sight {
        Sight {
            hidden: self.hidden_apps.iter().map(|app| app.id.clone()).collect(),
            only: self.only_app.as_ref().map(|app| app.id.clone()),
        }
    }
}

impl KnownApp {
    fn new(id: String) -> Self {
        Self {
            name: app_name(&id).to_owned(),
            id,
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        self.name.to_lowercase() == other.name.to_lowercase()
    }

    /// Somebody may have typed the name that people know. `None` without one.
    fn checked(self) -> Option<Self> {
        let typed = self.id.trim();
        let id = app_known_as(typed).unwrap_or(typed).to_owned();
        (!id.is_empty()).then(|| Self::new(id))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    /// The one permission the user gives: Sky-Dev may see the screen, send
    /// what it sees to the chosen provider, and use the mouse and keyboard.
    #[serde(alias = "controlAllowed")]
    pub allowed: bool,
    /// Sky-Dev may listen through the microphone, and send what is said to
    /// the chosen provider.
    pub hears: bool,
    /// What Sky-Dev does with a task.
    pub mode: ModeName,
    /// When to ask before a step.
    pub caution: Caution,
    #[serde(flatten)]
    pub choices: Choices,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            allowed: false,
            hears: false,
            // Without the permission, nothing happens in any of them.
            mode: ModeName::Control,
            caution: Caution::Dangerous,
            choices: Choices::default(),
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

    /// The user pressed Allow: everything Sky-Dev is for. It works the way that the
    /// settings show, also after that.
    pub fn agree(models: &Models) -> Result<()> {
        Self {
            allowed: true,
            hears: true,
            ..Self::load(models)?
        }
        .save(models)
    }

    /// The mode for this task and the ones after it.
    pub fn choose(models: &Models, mode: ModeName) -> Result<()> {
        Self {
            mode,
            ..Self::load(models)?
        }
        .save(models)
    }

    /// Gives or takes back seeing the screen and acting on it.
    pub fn allow(models: &Models, allowed: bool) -> Result<()> {
        let before = Self::load(models)?;
        Self {
            allowed,
            // Without it there is nothing to say to Sky-Dev.
            hears: before.hears && allowed,
            ..before
        }
        .save(models)
    }
}

#[tauri::command]
pub async fn preferences(app: AppHandle) -> Result<Preferences> {
    blocking(&app, Preferences::load).await
}

/// The switch in the settings for seeing the screen and acting on it.
#[tauri::command]
pub async fn allow_control(app: AppHandle, allowed: bool) -> Result<()> {
    blocking(&app, move |models| Preferences::allow(models, allowed)).await?;
    if !allowed {
        agent::stop(&app);
        voice::stop(&app);
    }
    Ok(())
}

/// The switch for listening, in the settings and on the card.
#[tauri::command]
pub async fn allow_microphone(app: AppHandle, allowed: bool) -> Result<()> {
    blocking(&app, move |models| {
        Preferences {
            hears: allowed,
            ..Preferences::load(models)?
        }
        .save(models)
    })
    .await?;
    if allowed {
        // It may have been waiting for this.
        voice::listen_again(&app);
    } else {
        voice::stop(&app);
    }
    Ok(())
}

/// What Sky-Dev does with a task from now on.
#[tauri::command]
pub async fn set_mode(app: AppHandle, mode: ModeName) -> Result<()> {
    blocking(&app, move |models| Preferences::choose(models, mode)).await
}

#[tauri::command]
pub async fn set_caution(app: AppHandle, caution: Caution) -> Result<()> {
    // It holds for what is going on right now as well.
    agent::set_caution(&app, caution);
    blocking(&app, move |models| {
        Preferences {
            caution,
            ..Preferences::load(models)?
        }
        .save(models)
    })
    .await
}

/// Takes over what the user has set, and returns what that is: a number out of
/// range is moved into it.
#[tauri::command]
pub async fn save_choices(app: AppHandle, choices: Choices) -> Result<Choices> {
    let choices = choices.checked()?;
    // Holds for the next look, also of a task that runs right now.
    set_sight(choices.sight());
    let (saved, language) = (choices.clone(), choices.language);
    blocking(&app, move |models| {
        Preferences {
            choices,
            ..Preferences::load(models)?
        }
        .save(models)
    })
    .await?;
    // From the next word on.
    voice::set_language(&app, language);
    Ok(saved)
}

/// Which apps Sky-Dev may see, from the start on, and in which language it talks. If
/// nobody knows, it sees none.
pub fn apply(app: &AppHandle) {
    let sight = match Preferences::load(&app.state::<Models>()) {
        Ok(preferences) => {
            voice::set_language(app, preferences.choices.language);
            preferences.choices.sight()
        }
        Err(error) => {
            tracing::error!(%error, "could not read which apps are hidden");
            Sight {
                hidden: Vec::new(),
                only: Some(String::new()),
            }
        }
    };
    set_sight(sight);
}

/// The apps that have a window open, for the user to choose from.
#[tauri::command]
pub async fn open_apps(app: AppHandle) -> Result<Vec<KnownApp>> {
    let open = System::run(&app, |platform| platform.apps.open_apps()).await;
    let open = open.map_err(|error| ModelsError::Told(error.to_string()))?;
    let mut apps: Vec<_> = open.into_iter().map(KnownApp::new).collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps.dedup_by(|one, other| one.is_same(other));
    Ok(apps)
}

#[tauri::command]
pub async fn starts_at_login(app: AppHandle) -> Result<bool> {
    app.autolaunch().is_enabled().map_err(not_changed)
}

#[tauri::command]
pub async fn set_starts_at_login(app: AppHandle, starts: bool) -> Result<()> {
    let manager = app.autolaunch();
    let changed = if starts {
        manager.enable()
    } else {
        manager.disable()
    };
    changed.map_err(not_changed)
}

fn not_changed(error: tauri_plugin_autostart::Error) -> ModelsError {
    tracing::warn!(%error, "could not set what starts at login");
    ModelsError::Told(
        "Your computer did not let Sky-Dev change what starts when you sign in. Try again, or add Sky-Dev in the settings of your system.".to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use sky_core::Caution;

    use super::{Choices, KnownApp, ModeName, Preferences};

    #[test]
    fn nothing_is_allowed_by_default() {
        let fresh: Preferences = serde_json::from_str("{}").unwrap();
        assert!(!fresh.allowed);
        assert!(!fresh.hears);
        assert_eq!(fresh.mode, ModeName::Control);
        assert_eq!(fresh.caution, Caution::Dangerous);
    }

    #[test]
    fn choices_from_older_versions_are_kept() {
        let old = r#"{"controlAllowed":true,"mode":"control"}"#;
        let preferences: Preferences = serde_json::from_str(old).unwrap();
        assert!(preferences.allowed);
        // Whoever allowed the screen before voice came was not asked about
        // the microphone.
        assert!(!preferences.hears);
        assert_eq!(preferences.mode, ModeName::Control);
        assert_eq!(preferences.choices, Choices::default());
        let saved = serde_json::to_string(&preferences).unwrap();
        assert!(saved.starts_with(
            r#"{"allowed":true,"hears":false,"mode":"control","caution":"dangerous","language":"english","instructions":"","pace":"normal","mostSteps":40"#
        ));
        assert_eq!(
            serde_json::from_str::<Preferences>(&saved).unwrap(),
            preferences
        );
    }

    #[test]
    fn what_the_user_sets_is_kept_in_its_range() {
        let app = |id: &str| KnownApp {
            id: id.to_owned(),
            name: id.to_owned(),
        };
        let choices = Choices {
            instructions: "  Write in British English.  ".to_owned(),
            most_steps: 5000,
            most_minutes: 0,
            picture_size: 1500,
            hidden_apps: vec![app(" WhatsApp "), app(""), app("whatsapp")],
            only_app: Some(app(" ")),
            budget_cents: Some(1),
            ..Choices::default()
        };
        let checked = choices.checked().unwrap();
        assert_eq!(checked.instructions, "Write in British English.");
        assert_eq!((checked.most_steps, checked.most_minutes), (200, 1));
        assert_eq!(
            (checked.picture_size, checked.budget_cents),
            (1568, Some(10))
        );
        assert_eq!(checked.hidden_apps, [app("WhatsApp")]);
        assert_eq!(checked.only_app, None);

        let secret = Choices {
            instructions: "Be brief.\nhunter2".to_owned(),
            ..Choices::default()
        };
        assert!(secret.checked().is_err());
    }
}
