//! Which providers and models the user chose, and what they have used.

mod check;
mod clipboard;
pub mod commands;
pub mod here;
mod listener;

use std::{collections::HashMap, sync::Arc};

use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use sky_providers::{CancellationToken, Client, ProviderError, ProviderId, Timing, Usage};
use sky_store::{Database, Keys, StoreError, UsageRecord};
use sky_whisper::Whisper;
use tauri::AppHandle;
use tauri::Manager;

use here::SpeechHere;
pub use listener::Listener;

/// The name next to the keys in Keychain Access and Credential Manager.
const KEY_SERVICE: &str = "com.aiwithrakshi.Sky-Dev";
const SETTING: &str = "models";
const TESTS: &str = "tested";
/// Takes the keys out of the computer's password store, and does nothing else.
/// For whoever removes Sky-Dev: they are not in its folders.
pub const FORGET_KEYS: &str = "--forget-keys";
/// Where the speech models are kept.
const SPEECH_MODELS: &str = "speech-models";

/// What a model is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Plans each step from the screen. Needs pictures and tools.
    Planner,
    /// Answers quick questions about risk.
    Decider,
    /// Turns what the user says into text. Tasks work without it, by typing.
    Transcriber,
}

/// The model chosen for a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub provider: ProviderId,
    pub model: sky_providers::ModelInfo,
    /// This exact model passed the test for its role.
    #[serde(default)]
    pub tested: bool,
}

impl Choice {
    pub fn log_speed(&self, what: &str, timing: Timing) {
        log_speed(what, self.provider.name(), &self.model.id, timing);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSettings {
    roles: HashMap<Role, Choice>,
    /// Where the user's own server is.
    server_address: Option<String>,
    /// If a model is chosen here, it goes before the Transcriber.
    #[serde(default)]
    speech_here: SpeechHere,
}

/// When a provider has answered last to a test of its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tested {
    /// In seconds since 1970.
    at: u64,
    /// How long it took.
    ms: u64,
}

pub struct Models {
    keys: Keys,
    pub database: Database,
    whisper: Arc<Whisper>,
}

/// Why a command did not work, in words the user can act on.
#[derive(Debug, thiserror::Error)]
pub enum ModelsError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("{0}")]
    Told(String),
    #[error("Sky-Dev was interrupted. Try again.")]
    Interrupted,
}

pub type Result<T> = std::result::Result<T, ModelsError>;

impl ModelsError {
    pub fn provider(provider: ProviderId) -> impl Fn(ProviderError) -> Self {
        move |error| {
            // The reason inside may quote the request, so it stays out.
            tracing::warn!(provider = provider.name(), %error, "provider error");
            Self::Told(error.explain(provider))
        }
    }
}

impl Models {
    /// Opens the user's data, or creates it on the first start.
    pub fn open(app: &AppHandle) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let directory = app.path().app_data_dir()?;
        std::fs::create_dir_all(&directory)?;
        // These are large, and Windows may copy the other folder to every
        // computer someone uses at work.
        let speech_models = app.path().app_local_data_dir()?.join(SPEECH_MODELS);
        Ok(Self {
            keys: Keys::new(KEY_SERVICE),
            database: Database::open(&directory.join("sky-dev.db"))?,
            whisper: Arc::new(Whisper::new(speech_models)),
        })
    }

    /// The model for a role, if one was chosen.
    pub fn choice(&self, role: Role) -> Result<Option<Choice>> {
        Ok(self.settings()?.roles.remove(&role))
    }

    fn settings(&self) -> Result<ModelSettings> {
        Ok(self.database.setting(SETTING)?.unwrap_or_default())
    }

    fn tests(&self) -> Result<HashMap<String, Tested>> {
        Ok(self.database.setting(TESTS)?.unwrap_or_default())
    }

    /// Remembers that a provider has answered, or `None` that nobody knows any more.
    fn has_tested(&self, provider: ProviderId, tested: Option<Tested>) -> Result<()> {
        let mut tests = self.tests()?;
        let name = key_name(provider).to_owned();
        match tested {
            Some(tested) => tests.insert(name, tested),
            None => tests.remove(&name),
        };
        Ok(self.database.save_setting(TESTS, &tests)?)
    }

    fn change(&self, change: impl FnOnce(&mut ModelSettings)) -> Result<()> {
        let mut settings = self.settings()?;
        change(&mut settings);
        Ok(self.database.save_setting(SETTING, &settings)?)
    }

    pub fn has_key(&self, provider: ProviderId) -> Result<bool> {
        Ok(self.key(provider)?.is_some())
    }

    /// Uses a model for a role from now on. `tested` says that it has just shown that it
    /// can do it.
    pub fn choose(
        &self,
        role: Role,
        provider: ProviderId,
        model: sky_providers::ModelInfo,
        tested: bool,
    ) -> Result<()> {
        self.change(|settings| {
            let choice = Choice {
                provider,
                model,
                tested,
            };
            settings.roles.insert(role, choice);
            // Whoever chooses a provider for this wants it to be used.
            if role == Role::Transcriber {
                settings.speech_here.model = None;
            }
        })
    }

    fn key(&self, provider: ProviderId) -> Result<Option<SecretString>> {
        Ok(self.keys.load(key_name(provider))?)
    }

    pub fn client(&self, provider: ProviderId) -> Result<Client> {
        self.client_with(provider, self.key(provider)?)
    }

    /// A client for a key that may not be saved yet.
    fn client_with(&self, provider: ProviderId, key: Option<SecretString>) -> Result<Client> {
        let address = match provider {
            ProviderId::Compatible => Some(self.settings()?.server_address.ok_or_else(|| {
                ModelsError::Told("Enter the address of your server first.".to_owned())
            })?),
            _ if key.is_none() => {
                return Err(ModelsError::Told(format!(
                    "Add your {} key first.",
                    provider.name()
                )));
            }
            _ => None,
        };
        Client::new(provider, key, address.as_deref()).map_err(ModelsError::provider(provider))
    }

    /// `kept` is the number of the task in the history, if it is there.
    pub fn record(
        &self,
        task: &str,
        kept: Option<i64>,
        choice: &Choice,
        usage: Usage,
    ) -> Result<()> {
        Ok(self.database.add_usage(&UsageRecord {
            task: task.to_owned(),
            task_id: kept,
            provider: choice.provider.name().to_owned(),
            model: choice.model.id.clone(),
            input_tokens: usage.total_input(),
            output_tokens: usage.output,
            nanodollars: usage.nanodollars(choice.model.price),
        })?)
    }
}

/// These names are saved, so they must not change.
/// See [`FORGET_KEYS`].
///
/// # Errors
///
/// Returns an error if the password store cannot be used.
pub fn forget_keys() -> std::result::Result<(), StoreError> {
    let keys = Keys::new(KEY_SERVICE);
    let mut all = ProviderId::ALL.into_iter();
    all.try_for_each(|provider| keys.remove(key_name(provider)))
}

const fn key_name(provider: ProviderId) -> &'static str {
    match provider {
        ProviderId::Anthropic => "anthropic",
        ProviderId::OpenAi => "openai",
        ProviderId::OpenRouter => "openrouter",
        ProviderId::ElevenLabs => "elevenlabs",
        ProviderId::Compatible => "compatible",
    }
}

/// Runs work that may block on a thread where it cannot freeze the windows.
pub async fn blocking<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&Models) -> Result<T> + Send + 'static,
) -> Result<T> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<Models>()))
        .await
        .map_err(|error| {
            tracing::error!(%error, "background work stopped");
            ModelsError::Interrupted
        })?
}

/// For work the user has no way to stop. It ends by itself after a timeout.
fn never() -> CancellationToken {
    CancellationToken::new()
}

fn log_speed(what: &str, provider: &str, model: &str, timing: Timing) {
    tracing::info!(
        what,
        provider,
        model,
        first_ms = timing.first.as_millis() as u64,
        total_ms = timing.total.as_millis() as u64,
        "model replied"
    );
}
