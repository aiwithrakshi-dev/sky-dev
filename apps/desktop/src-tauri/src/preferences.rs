//! How the user wants Sky-Dev to work.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};
use sky_core::{Asks, Caution, Language, Pace, is_a_bare_secret};
use sky_platform::{Sight, app_known_as, app_name, set_sight, set_speech_speed};
use tauri::{AppHandle, Manager, Theme};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    agent, history,
    models::{Models, ModelsError, Result, blocking},
    orb,
    places::Place,
    platform::System,
    startup, tray, voice,
};

const SETTING: &str = "preferences";
/// Sky-Dev was started by the system, and not by the user.
pub const AT_LOGIN: &str = "--at-login";
const LONGEST_INSTRUCTIONS: usize = 2000;
/// Notes for single apps. The settings have as many.
const MOST_NOTES: usize = 30;
const LONGEST_APP: usize = 60;
const LONGEST_NOTE: usize = 300;
/// How long the history can be kept, in days.
const DAYS: RangeInclusive<u32> = 1..=3650;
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

/// How light the windows of Sky-Dev are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    /// As the rest of the computer.
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeechSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl SpeechSpeed {
    /// Compared to the usual speed of a voice.
    fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.8,
            Self::Normal => 1.0,
            Self::Fast => 1.2,
        }
    }
}

/// What Sky-Dev always does in one app, in the words of the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppNote {
    pub app: String,
    pub note: String,
}

/// What the user can set about the work itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choices {
    /// The one language in which Sky-Dev hears, thinks and speaks.
    pub language: Language,
    /// What the user always wants, in their own words.
    pub instructions: String,
    /// They count. Otherwise they are only kept.
    pub follows_instructions: bool,
    /// The same, but each only for one app.
    pub app_notes: Vec<AppNote>,
    pub pace: Pace,
    pub most_steps: u32,
    pub most_minutes: u32,
    /// The longer side of the pictures that a model gets, in pixels.
    pub picture_size: u32,
    /// Sky-Dev never sees these. Password managers are always left out as well.
    pub hidden_apps: Vec<KnownApp>,
    /// Private mode: Sky-Dev sees nothing but this app.
    pub only_app: Option<KnownApp>,
    /// The app of the private mode, also while that is off.
    pub last_only_app: Option<KnownApp>,
    pub keeps_history: bool,
    /// Older tasks go by themselves. `None` keeps them all.
    pub history_days: Option<u32>,
    /// Learns from talks and tasks, and uses what it has learned.
    pub learns: bool,
    /// Keeps the pictures of each task, for finding mistakes.
    pub keeps_pictures: bool,
    /// For a day.
    pub budget_cents: Option<u64>,
    /// Asks GitHub once a day whether there is a newer version.
    pub looks_for_updates: bool,
    pub appearance: Appearance,
    /// Where the agent is while it talks with the user.
    pub place: Place,
    /// The kingfisher flies in the card while it works.
    pub shows_bird: bool,
    /// The card stays after a task until the user puts it away.
    pub keeps_card: bool,
    pub speech_speed: SpeechSpeed,
    /// The microphone that it listens through. `None` for the one of the system.
    pub microphone: Option<String>,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            language: Language::default(),
            instructions: String::new(),
            follows_instructions: true,
            app_notes: Vec::new(),
            pace: Pace::default(),
            most_steps: 40,
            most_minutes: 10,
            picture_size: 1280,
            hidden_apps: Vec::new(),
            only_app: None,
            last_only_app: None,
            keeps_history: true,
            history_days: None,
            learns: true,
            keeps_pictures: false,
            budget_cents: None,
            looks_for_updates: true,
            appearance: Appearance::default(),
            place: Place::default(),
            shows_bird: true,
            keeps_card: false,
            speech_speed: SpeechSpeed::default(),
            microphone: None,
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
        if self.app_notes.iter().any(|one| is_a_bare_secret(&one.note)) {
            return Err(ModelsError::Told(
                "This note looks like a password or a code. Take it out: notes are sent to your AI provider with every task.".to_owned(),
            ));
        }
        self.app_notes = self
            .app_notes
            .iter()
            .filter_map(AppNote::checked)
            .take(MOST_NOTES)
            .collect();
        self.history_days = self
            .history_days
            .map(|days| days.clamp(*DAYS.start(), *DAYS.end()));
        self.microphone = self.microphone.filter(|name| !name.trim().is_empty());
        self.most_steps = self.most_steps.clamp(*STEPS.start(), *STEPS.end());
        self.most_minutes = self.most_minutes.clamp(*MINUTES.start(), *MINUTES.end());
        let wanted = self.picture_size;
        self.picture_size = PICTURES
            .into_iter()
            .min_by_key(|size| size.abs_diff(wanted))
            .unwrap_or(wanted);
        self.only_app = self.only_app.and_then(KnownApp::checked);
        self.last_only_app = self
            .only_app
            .clone()
            .or(self.last_only_app.and_then(KnownApp::checked));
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

    /// Everything that the user wants in every task, as it is told to the model.
    pub fn standing(&self) -> String {
        let notes = self
            .app_notes
            .iter()
            .map(|AppNote { app, note }| format!("Only while you work in {app:?}: {note}"));
        let all: Vec<_> = Some(self.instructions.clone())
            .filter(|words| self.follows_instructions && !words.is_empty())
            .into_iter()
            .chain(notes)
            .collect();
        all.join("\n")
    }

    /// Whatever of it holds at once, and not only from the next task on.
    fn apply(&self, app: &AppHandle) {
        set_sight(self.sight());
        set_speech_speed(self.speech_speed.factor());
        app.set_theme(match self.appearance {
            Appearance::System => None,
            Appearance::Dark => Some(Theme::Dark),
            Appearance::Light => Some(Theme::Light),
        });
        orb::use_place(app, self.place);
        voice::use_microphone(app, self.microphone.clone());
        voice::set_language(app, self.language);
    }

    fn sight(&self) -> Sight {
        Sight {
            hidden: self.hidden_apps.iter().map(|app| app.id.clone()).collect(),
            only: self.only_app.as_ref().map(|app| app.id.clone()),
        }
    }
}

impl AppNote {
    /// On one line, and `None` if something is missing.
    fn checked(&self) -> Option<Self> {
        let short = |text: &str, most: usize| -> String {
            let words: Vec<_> = text.split_whitespace().collect();
            words.join(" ").chars().take(most).collect()
        };
        let (app, note) = (
            short(&self.app, LONGEST_APP),
            short(&self.note, LONGEST_NOTE),
        );
        (!app.is_empty() && !note.is_empty()).then_some(Self { app, note })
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
    /// About what, if it asks before what is dangerous.
    pub asks: Asks,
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
            caution: Caution::Essentials,
            asks: Asks::default(),
            choices: Choices::default(),
        }
    }
}

/// Where it is kept that they were moved to the level that only asks about the essentials.
const MOVED: &str = "moved-to-essentials";

impl Preferences {
    /// The usual level was another one until version 0.16. Whoever had that one gets the new
    /// one, once. Whoever has chosen another level has a reason for it.
    fn moved(self) -> Self {
        if self.caution != Caution::Dangerous {
            return self;
        }
        Self {
            caution: Caution::Essentials,
            // They meant something else at the old level.
            asks: Asks::default(),
            ..self
        }
    }

    fn move_once(models: &Models) -> Result<()> {
        if models.database.setting(MOVED)?.unwrap_or(false) {
            return Ok(());
        }
        Self::load(models)?.moved().save(models)?;
        Ok(models.database.save_setting(MOVED, &true)?)
    }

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
    blocking(&app, move |models| Preferences::choose(models, mode)).await?;
    tray::renew(&app);
    Ok(())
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

/// About what it asks, from the next step on.
#[tauri::command]
pub async fn set_asks(app: AppHandle, asks: Asks) -> Result<()> {
    agent::set_asks(&app, asks);
    blocking(&app, move |models| {
        Preferences {
            asks,
            ..Preferences::load(models)?
        }
        .save(models)
    })
    .await
}

pub async fn is_private(app: &AppHandle) -> Result<bool> {
    let preferences = blocking(app, Preferences::load).await?;
    Ok(preferences.choices.only_app.is_some())
}

/// Switches the private mode on, with the app that it was for last, or off. Returns
/// whether there is such an app.
pub async fn set_private(app: &AppHandle, is_private: bool) -> Result<bool> {
    let preferences = blocking(app, Preferences::load).await?;
    let mut choices = preferences.choices;
    if is_private && choices.last_only_app.is_none() {
        return Ok(false);
    }
    choices.only_app = choices.last_only_app.clone().filter(|_| is_private);
    save_choices(app.clone(), choices).await?;
    Ok(true)
}

/// Takes over what the user has set, and returns what that is: a number out of
/// range is moved into it.
#[tauri::command]
pub async fn save_choices(app: AppHandle, choices: Choices) -> Result<Choices> {
    let choices = choices.checked()?;
    // Holds for the next look, also of a task that runs right now.
    set_sight(choices.sight());
    let saved = choices.clone();
    blocking(&app, move |models| {
        Preferences {
            choices,
            ..Preferences::load(models)?
        }
        .save(models)?;
        history::forget_the_old(models);
        Ok(())
    })
    .await?;
    // From the next word on.
    saved.apply(&app);
    tray::renew(&app);
    Ok(saved)
}

/// Which apps Sky-Dev may see, from the start on, and in which language it talks. If
/// nobody knows, it sees none.
pub fn apply(app: &AppHandle) {
    let models = app.state::<Models>();
    if let Err(error) = Preferences::move_once(&models) {
        tracing::warn!(%error, "could not move the user to the new level");
    }
    match Preferences::load(&models) {
        Ok(preferences) => {
            preferences.choices.apply(app);
            history::forget_the_old(&models);
        }
        Err(error) => {
            tracing::error!(%error, "could not read which apps are hidden");
            set_sight(Sight {
                hidden: Vec::new(),
                only: Some(String::new()),
            });
        }
    }
}

/// Where it is kept that the first steps are done.
const WELCOMED: &str = "welcomed";

/// Whether the settings open as usual, and not with the first steps. Whoever has set up
/// everything before there were any does not need them.
#[tauri::command]
pub async fn is_welcomed(app: AppHandle) -> Result<bool> {
    let is_known = blocking(&app, |models| {
        let is_done = models.database.setting(WELCOMED)?.unwrap_or(false);
        Ok(is_done || Preferences::load(models)?.allowed)
    });
    Ok(is_known.await? || agent::is_set_up(&app))
}

#[tauri::command]
pub async fn set_welcomed(app: AppHandle) -> Result<()> {
    blocking(&app, |models| {
        Ok(models.database.save_setting(WELCOMED, &true)?)
    })
    .await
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
    blocking(&app, move |models| startup::remember(models, starts)).await?;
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
    use sky_core::{Asks, Caution};

    use super::{AppNote, Choices, KnownApp, ModeName, Preferences};

    #[test]
    fn nothing_is_allowed_by_default() {
        let fresh: Preferences = serde_json::from_str("{}").unwrap();
        assert!(!fresh.allowed);
        assert!(!fresh.hears);
        assert_eq!(fresh.mode, ModeName::Control);
        assert_eq!(fresh.caution, Caution::Essentials);
    }

    #[test]
    fn only_the_old_usual_level_is_moved() {
        let at = |caution| Preferences {
            caution,
            asks: Asks {
                send: true,
                ..Asks::default()
            },
            allowed: true,
            ..Preferences::default()
        };
        let moved = at(Caution::Dangerous).moved();
        assert_eq!(
            (moved.caution, moved.asks),
            (Caution::Essentials, Asks::default())
        );
        assert!(moved.allowed);
        for caution in [Caution::Always, Caution::Never, Caution::Essentials] {
            assert_eq!(at(caution).moved(), at(caution));
        }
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
            r#"{"allowed":true,"hears":false,"mode":"control","caution":"essentials","asks":{"send":false,"delete":false,"close":false,"shell":false},"language":"english","instructions":"","followsInstructions":true,"appNotes":[],"pace":"normal","mostSteps":40"#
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

    #[test]
    fn a_note_counts_in_its_own_app() {
        let note = |app: &str, note: &str| AppNote {
            app: app.to_owned(),
            note: note.to_owned(),
        };
        let choices = Choices {
            instructions: "Be brief.".to_owned(),
            app_notes: vec![
                note(" Gmail ", "Show me the draft\nfirst."),
                note("", "Nowhere"),
                note("Word", " "),
            ],
            history_days: Some(0),
            ..Choices::default()
        };
        let checked = choices.checked().unwrap();
        assert_eq!(
            checked.app_notes,
            [note("Gmail", "Show me the draft first.")]
        );
        assert_eq!(checked.history_days, Some(1));
        assert_eq!(
            checked.standing(),
            "Be brief.\nOnly while you work in \"Gmail\": Show me the draft first."
        );
        assert_eq!(Choices::default().standing(), "");
        let secret = Choices {
            app_notes: vec![note("Bank", "hunter2")],
            ..Choices::default()
        };
        assert!(secret.checked().is_err());
    }
}
