//! What Sky-Dev has learned about the user and this computer. It is kept in the database on
//! this computer until the user deletes it. See `memory.rs` in sky-core.

use std::time::Duration;

use sky_core::{Learn, Learned, Lesson, that_help};
use sky_providers::{CancellationToken, Client};
use sky_store::KeptLesson;
use tauri::{AppHandle, Manager};
use tokio::{sync::Mutex, time::timeout};

use crate::{
    history,
    models::{Choice, Models, ModelsError, Result, Role, blocking},
    preferences::Preferences,
    voice,
};

/// Nobody waits for it, but it must not hang around for ever.
const PATIENCE: Duration = Duration::from_secs(90);
/// One look back after the other, so that each knows what the one before has kept.
static LEARNING: Mutex<()> = Mutex::const_new(());

/// Something that Sky-Dev may learn from.
pub struct Happened {
    pub said: String,
    /// Empty if it was only talked about.
    pub steps: Vec<String>,
    pub answered: String,
    pub worked: bool,
    /// What it is called in the usage, and its number in the history.
    pub title: String,
    pub kept: Option<i64>,
}

fn known(models: &Models) -> Result<Vec<Lesson>> {
    let lessons = models.database.lessons()?.into_iter();
    Ok(lessons
        .map(
            |KeptLesson {
                 id, is_way, text, ..
             }| Lesson { id, is_way, text },
        )
        .collect())
}

/// What helps with a wish. A task goes on without it if it cannot be read.
pub async fn for_a_wish(app: &AppHandle, wish: &str) -> Vec<Lesson> {
    let known = blocking(app, |models| {
        if !Preferences::load(models)?.choices.learns {
            return Ok(Vec::new());
        }
        known(models)
    });
    let known = known
        .await
        .inspect_err(|error| tracing::warn!(%error, "could not read what was learned"));
    that_help(known.unwrap_or_default(), wish)
}

/// Looks back at something, without making anybody wait.
pub fn learn(app: &AppHandle, happened: Happened) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _one = LEARNING.lock().await;
        match look_back(&app, &happened).await {
            Ok(learned) => {
                tracing::info!(
                    added = learned.add.len(),
                    forgotten = learned.forget.len(),
                    "looked back"
                );
                if let Some((_, lesson)) = learned.add.last() {
                    voice::show_note(&app, voice::language(&app).remembered(lesson));
                }
            }
            // The user has what they wanted, and can do nothing about this.
            Err(error) => tracing::warn!(%error, "could not learn from it"),
        }
    });
}

struct Prepared {
    planner: Client,
    choice: Choice,
    known: Vec<Lesson>,
}

fn prepare(models: &Models) -> Result<Option<Prepared>> {
    let preferences = Preferences::load(models)?;
    if !preferences.allowed || !preferences.choices.learns {
        return Ok(None);
    }
    let Some(choice) = models.choice(Role::Planner)? else {
        return Ok(None);
    };
    Ok(Some(Prepared {
        planner: models.client(choice.provider)?,
        choice,
        known: known(models)?,
    }))
}

async fn look_back(app: &AppHandle, happened: &Happened) -> Result<Learned> {
    // Nobody has asked for this, so it never goes over the budget.
    if history::spent(app).await.is_some() {
        return Ok(Learned::default());
    }
    let Some(Prepared {
        planner,
        choice,
        known,
    }) = blocking(app, prepare).await?
    else {
        return Ok(Learned::default());
    };
    let learn = Learn {
        planner: &planner,
        model: &choice.model.id,
        language: voice::language(app),
        known: &known,
        said: &happened.said,
        steps: &happened.steps,
        answered: &happened.answered,
        worked: happened.worked,
    };
    // Dropping it ends the request.
    let never = CancellationToken::new();
    let Ok(asked) = timeout(PATIENCE, learn.go(&never)).await else {
        tracing::warn!("looking back took too long");
        return Ok(Learned::default());
    };
    let (learned, usage, timing) = asked.map_err(ModelsError::provider(choice.provider))?;
    choice.log_speed("memory", timing);
    let (title, kept) = (happened.title.clone(), happened.kept);
    blocking(app, move |models| {
        models.record(&title, kept, &choice, usage)?;
        // They may have turned it off while the model was thinking.
        if !Preferences::load(models)?.choices.learns {
            return Ok(Learned::default());
        }
        models.database.learn(&learned.add, &learned.forget)?;
        Ok(learned)
    })
    .await
}

#[tauri::command]
pub async fn lessons(app: AppHandle) -> Result<Vec<KeptLesson>> {
    blocking(&app, |models| Ok(models.database.lessons()?)).await
}

#[tauri::command]
pub async fn forget_lesson(app: AppHandle, id: i64) -> Result<()> {
    blocking(&app, move |models| Ok(models.database.learn(&[], &[id])?)).await
}

#[tauri::command]
pub async fn forget_everything(app: AppHandle) -> Result<()> {
    // What was said lately would teach it the same again.
    crate::agent::talk::forget(&app);
    blocking(&app, |models| Ok(models.database.forget_lessons()?)).await
}
