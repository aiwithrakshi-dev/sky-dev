//! Which providers and models the user chose, and what they have used.

mod check;
mod clipboard;
pub mod commands;

use std::collections::HashMap;

use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use sky_providers::{CancellationToken, Client, ProviderError, ProviderId, Reply, Usage};
use sky_store::{Database, Keys, StoreError, UsageRecord};
use tauri::AppHandle;
use tauri::Manager;

/// The name next to the keys in Keychain Access and Credential Manager.
const KEY_SERVICE: &str = "com.aiwithrakshi.Sky-Dev";
const SETTING: &str = "models";
const CONSENT: &str = "consent";

/// What a model is used for. Speech arrives with voice in Phase 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Plans each step from the screen. Needs pictures and tools.
    Planner,
    /// Answers quick questions about risk.
    Decider,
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSettings {
    roles: HashMap<Role, Choice>,
    /// Where the user's own server is.
    server_address: Option<String>,
}

pub struct Models {
    keys: Keys,
    pub database: Database,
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
    fn provider(provider: ProviderId) -> impl Fn(ProviderError) -> Self {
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
        Ok(Self {
            keys: Keys::new(KEY_SERVICE),
            database: Database::open(&directory.join("sky-dev.db"))?,
        })
    }

    /// The model for a role, if one was chosen.
    pub fn choice(&self, role: Role) -> Result<Option<Choice>> {
        Ok(self.settings()?.roles.remove(&role))
    }

    /// Whether the user agreed to send their screen to these providers.
    pub fn has_consent(&self, providers: &[ProviderId]) -> Result<bool> {
        let agreed = self.agreed()?;
        Ok(providers.iter().all(|provider| agreed.contains(provider)))
    }

    pub fn save_consent(&self, providers: &[ProviderId]) -> Result<()> {
        let mut agreed = self.agreed()?;
        for provider in providers {
            if !agreed.contains(provider) {
                agreed.push(*provider);
            }
        }
        Ok(self.database.save_setting(CONSENT, &agreed)?)
    }

    fn agreed(&self) -> Result<Vec<ProviderId>> {
        Ok(self.database.setting(CONSENT)?.unwrap_or_default())
    }

    fn settings(&self) -> Result<ModelSettings> {
        Ok(self.database.setting(SETTING)?.unwrap_or_default())
    }

    fn change(&self, change: impl FnOnce(&mut ModelSettings)) -> Result<()> {
        let mut settings = self.settings()?;
        change(&mut settings);
        Ok(self.database.save_setting(SETTING, &settings)?)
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

    pub fn record(&self, task: &str, choice: &Choice, usage: Usage) -> Result<()> {
        Ok(self.database.add_usage(&UsageRecord {
            task: task.to_owned(),
            provider: choice.provider.name().to_owned(),
            model: choice.model.id.clone(),
            input_tokens: usage.total_input(),
            output_tokens: usage.output,
            nanodollars: usage.nanodollars(choice.model.price),
        })?)
    }
}

/// These names are saved, so they must not change.
const fn key_name(provider: ProviderId) -> &'static str {
    match provider {
        ProviderId::Anthropic => "anthropic",
        ProviderId::OpenAi => "openai",
        ProviderId::OpenRouter => "openrouter",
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

fn log_speed(what: &str, choice: &Choice, reply: &Reply) {
    tracing::info!(
        what,
        provider = choice.provider.name(),
        model = choice.model.id,
        first_ms = reply.timing.first.as_millis() as u64,
        total_ms = reply.timing.total.as_millis() as u64,
        "model replied"
    );
}
