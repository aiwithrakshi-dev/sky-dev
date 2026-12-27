//! What the Models page may ask for. No command returns a key.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sky_providers::{ModelInfo, PRICES_FROM, ProviderId};
use sky_store::{TaskTotal, Totals, Week};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use super::{
    ModelSettings, Models, ModelsError, Result, Role, Tested, blocking, check, clipboard, key_name,
    never,
};
use crate::voice;

const TASKS_SHOWN: u32 = 10;
const VOICE_NEXT: &str =
    "Connected. Now enter a voice ID, or choose one of your voices. Then press “Save and test”.";
/// Those that the user keeps no history of, or has deleted from it.
const OTHER_TASKS: &str = "Tasks that are not in the history";

/// Sent to the page as its message.
impl Serialize for ModelsError {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsStatus {
    providers: Vec<ProviderStatus>,
    #[serde(flatten)]
    settings: ModelSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderStatus {
    id: ProviderId,
    name: &'static str,
    has_key: bool,
    /// When it has answered last, and how fast. `None` if it never has.
    tested: Option<Tested>,
}

/// It has answered now, and it took this long.
fn answered_since(start: Instant) -> Tested {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    Tested {
        at: now.unwrap_or_default().as_secs(),
        ms: start.elapsed().as_millis() as u64,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    today: Totals,
    #[serde(flatten)]
    week: Week,
    tasks: Vec<TaskTotal>,
    prices_from: &'static str,
}

#[tauri::command]
pub async fn models_status(app: AppHandle) -> Result<ModelsStatus> {
    blocking(&app, |models| {
        let tests = models.tests()?;
        let providers = ProviderId::ALL
            .into_iter()
            .map(|id| {
                Ok(ProviderStatus {
                    id,
                    name: id.name(),
                    has_key: models.has_key(id)?,
                    tested: tests.get(key_name(id)).copied(),
                })
            })
            .collect::<Result<_>>()?;
        Ok(ModelsStatus {
            providers,
            settings: models.settings()?,
        })
    })
    .await
}

/// Saves the key on the clipboard if the provider accepts it.
#[tauri::command]
pub async fn paste_key(app: AppHandle, provider: ProviderId) -> Result<String> {
    let (key, client) = blocking(&app, move |models| {
        let key = clipboard::read_key(provider)?;
        let client = models.client_with(provider, Some(key.clone()))?;
        Ok((key, client))
    })
    .await?;
    let start = Instant::now();
    let found = client
        .models(&never())
        .await
        .map_err(ModelsError::provider(provider))?;
    let tested = answered_since(start);
    blocking(&app, move |models| {
        models.keys.save(key_name(provider), &key)?;
        models.has_tested(provider, Some(tested))?;
        clipboard::forget_key(&key);
        Ok(())
    })
    .await?;
    voice::key_changed(&app, provider).await;
    Ok(if provider == ProviderId::ElevenLabs {
        VOICE_NEXT.to_owned()
    } else {
        connected(&found)
    })
}

#[tauri::command]
pub async fn remove_key(app: AppHandle, provider: ProviderId) -> Result<()> {
    blocking(&app, move |models| {
        models.keys.remove(key_name(provider))?;
        models.has_tested(provider, None)
    })
    .await?;
    // An open microphone would go on using it.
    voice::key_changed(&app, provider).await;
    Ok(())
}

/// Opens the page of the provider's website where keys are made.
#[tauri::command]
pub async fn open_key_page(app: AppHandle, provider: ProviderId) -> Result<()> {
    let page = match provider {
        ProviderId::Anthropic => "https://platform.claude.com/settings/keys",
        ProviderId::OpenAi => "https://platform.openai.com/api-keys",
        ProviderId::OpenRouter => "https://openrouter.ai/settings/keys",
        ProviderId::ElevenLabs => "https://elevenlabs.io/app/settings/api-keys",
        ProviderId::Compatible => return Ok(()),
    };
    app.opener().open_url(page, None::<&str>).map_err(|error| {
        tracing::warn!(%error, "could not open the browser");
        ModelsError::Told(format!("Your browser did not open. Go to {page} yourself."))
    })
}

/// Saves the address only if a server answers there.
#[tauri::command]
pub async fn set_server_address(app: AppHandle, address: String) -> Result<String> {
    const PROVIDER: ProviderId = ProviderId::Compatible;
    let (address, client) = blocking(&app, move |models| {
        let key = models.key(PROVIDER)?;
        let client = sky_providers::Client::new(PROVIDER, key, Some(&address))
            .map_err(ModelsError::provider(PROVIDER))?;
        Ok((address, client))
    })
    .await?;
    let start = Instant::now();
    let found = client
        .models(&never())
        .await
        .map_err(ModelsError::provider(PROVIDER))?;
    let tested = answered_since(start);
    blocking(&app, move |models| {
        models.has_tested(PROVIDER, Some(tested))?;
        models.change(|settings| settings.server_address = Some(address.trim().to_owned()))
    })
    .await?;
    Ok(connected(&found))
}

#[tauri::command]
pub async fn test_connection(app: AppHandle, provider: ProviderId) -> Result<String> {
    let start = Instant::now();
    let answer = list_models(app.clone(), provider, None).await;
    let tested = answer.is_ok().then(|| answered_since(start));
    blocking(&app, move |models| models.has_tested(provider, tested)).await?;
    let found = answer?;
    // Nobody chooses among its models, so nobody wants to know how many there are.
    Ok(if provider == ProviderId::ElevenLabs {
        "Connected. ElevenLabs accepts this key.".to_owned()
    } else {
        connected(&found)
    })
}

/// The models of a provider. With a role, only the ones that can do that
/// work, as far as the provider says.
#[tauri::command]
pub async fn list_models(
    app: AppHandle,
    provider: ProviderId,
    role: Option<Role>,
) -> Result<Vec<ModelInfo>> {
    let client = blocking(&app, move |models| models.client(provider)).await?;
    let found = match role {
        Some(Role::Transcriber) => client.speech_models(&never()).await,
        // For the others, the list shows what each model can do.
        Some(Role::Planner | Role::Decider) | None => client.models(&never()).await,
    };
    found.map_err(ModelsError::provider(provider))
}

#[tauri::command]
pub async fn set_role(
    app: AppHandle,
    role: Role,
    provider: ProviderId,
    model: ModelInfo,
) -> Result<()> {
    blocking(&app, move |models| {
        models.choose(role, provider, model, false)
    })
    .await?;
    if role == Role::Transcriber {
        voice::listener_changed(&app);
    }
    Ok(())
}

/// Sends the chosen model a small test, which the provider charges for.
#[tauri::command]
pub async fn check_role(app: AppHandle, role: Role) -> Result<String> {
    let (choice, client) = blocking(&app, move |models| {
        let choice = models
            .settings()?
            .roles
            .remove(&role)
            .ok_or_else(|| ModelsError::Told("Choose a model first.".to_owned()))?;
        let client = models.client(choice.provider)?;
        Ok((choice, client))
    })
    .await?;
    let result = check::run(&app.state::<Models>(), &client, role, &choice).await;
    let passed = result.is_ok();
    blocking(&app, move |models| {
        models.change(|settings| {
            // The user may have chosen another one in the meantime.
            if let Some(current) = settings.roles.get_mut(&role)
                && current.provider == choice.provider
                && current.model.id == choice.model.id
            {
                current.tested = passed;
            }
        })
    })
    .await?;
    result
}

#[tauri::command]
pub async fn usage(app: AppHandle) -> Result<UsageSummary> {
    blocking(&app, |models| {
        let mut tasks = models.database.usage_by_task(TASKS_SHOWN)?;
        for task in tasks.iter_mut().filter(|task| task.task.is_empty()) {
            OTHER_TASKS.clone_into(&mut task.task);
        }
        Ok(UsageSummary {
            today: models.database.usage_today()?,
            week: models.database.usage_this_week()?,
            tasks,
            prices_from: PRICES_FROM,
        })
    })
    .await
}

fn connected(models: &[ModelInfo]) -> String {
    match models.len() {
        0 => "Connected, but there are no models yet. Add one on your server.".to_owned(),
        1 => "Connected. 1 model is available.".to_owned(),
        count => format!("Connected. {count} models are available."),
    }
}
