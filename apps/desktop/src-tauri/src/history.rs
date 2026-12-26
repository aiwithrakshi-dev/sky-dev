//! What Sky-Dev has done, for the user to look up, and what today may cost.
//! Everything stays on this computer.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use sky_store::PastTask;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::{
    models::{Models, ModelsError, Result, blocking},
    preferences::{Choices, ModeName, Preferences},
};

/// Where the pictures of tasks are, if the user wants them kept.
const PICTURES: &str = "task-pictures";
/// Of so many tasks. They are large.
const MOST_TASKS_WITH_PICTURES: usize = 20;
/// A billionth of a dollar is what the usage is counted in.
const CENT: u64 = 10_000_000;

/// What the user has allowed beyond the budget of today: how much was spent then,
/// and how much may be now.
static MORE: Mutex<Option<(u64, u64)>> = Mutex::new(None);

/// A budget that is used up, in words for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spent {
    pub limit: String,
    pub spent: String,
}

/// Notes that a task begins. `None` if the user wants no history, or if it could
/// not be written: the task is what matters.
pub async fn begin(
    app: &AppHandle,
    choices: &Choices,
    request: &str,
    mode: ModeName,
) -> Option<i64> {
    if !choices.keeps_history {
        return None;
    }
    let request = request.to_owned();
    let mode = serde_json::to_value(mode).ok()?.as_str()?.to_owned();
    blocking(app, move |models| {
        Ok(models.database.begin_task(&request, &mode)?)
    })
    .await
    .inspect_err(|error| tracing::warn!(%error, "could not begin the history of a task"))
    .ok()
}

/// Notes how it ended.
pub async fn end(app: &AppHandle, id: i64, steps: Vec<String>, worked: bool, outcome: String) {
    let ended = blocking(app, move |models| {
        Ok(models.database.end_task(id, &steps, worked, &outcome)?)
    });
    if let Err(error) = ended.await {
        tracing::warn!(%error, "could not end the history of a task");
    }
}

fn pictures(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_local_data_dir()?.join(PICTURES))
}

/// A folder for the pictures of one task, if the user wants them kept. The oldest
/// ones make room for it.
pub async fn folder_for_pictures(app: &AppHandle, choices: &Choices) -> Option<PathBuf> {
    if !choices.keeps_pictures {
        return None;
    }
    let all = pictures(app).ok()?;
    let made = tauri::async_runtime::spawn_blocking(move || {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let folder = all.join(now.as_secs().to_string());
        fs::create_dir_all(&folder)?;
        make_room(&all)?;
        Ok::<_, std::io::Error>(folder)
    });
    made.await
        .ok()?
        .inspect_err(|error| tracing::warn!(%error, "could not keep the pictures of a task"))
        .ok()
}

/// Their names are the times when they were made, so they sort by age.
fn make_room(all: &Path) -> std::io::Result<()> {
    let mut folders: Vec<_> = fs::read_dir(all)?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    folders.sort_unstable();
    let old = folders.len().saturating_sub(MOST_TASKS_WITH_PICTURES);
    folders.iter().take(old).try_for_each(fs::remove_dir_all)
}

#[tauri::command]
pub async fn history(app: AppHandle) -> Result<Vec<PastTask>> {
    blocking(&app, |models| Ok(models.database.tasks()?)).await
}

/// Takes away everything that says what the user has done.
#[tauri::command]
pub async fn wipe_history(app: AppHandle) -> Result<()> {
    let pictures = pictures(&app).ok();
    blocking(&app, move |models| {
        models.database.wipe_tasks()?;
        match pictures.map(fs::remove_dir_all) {
            Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => {
                tracing::warn!(%error, "could not delete the pictures of tasks");
                Err(ModelsError::Told(
                    "The history is gone, but some pictures are still open in another app. Close it, then delete the history once more.".to_owned(),
                ))
            }
            _ => Ok(()),
        }
    })
    .await
}

#[tauri::command]
pub async fn open_pictures(app: AppHandle) -> Result<()> {
    let failed = |error: &dyn std::fmt::Display| {
        tracing::warn!(%error, "could not open the folder with pictures");
        ModelsError::Told(
            "The folder could not be opened. Try again after the next task.".to_owned(),
        )
    };
    let folder = pictures(&app).map_err(|error| failed(&error))?;
    fs::create_dir_all(&folder).map_err(|error| failed(&error))?;
    app.opener()
        .open_path(folder.to_string_lossy(), None::<&str>)
        .map_err(|error| failed(&error))
}

/// Set if the money for today is used up. If nobody can tell, the task goes on:
/// the budget is no safety rule.
pub async fn spent(app: &AppHandle) -> Option<Spent> {
    let today = blocking(app, |models| {
        let budget = Preferences::load(models)?.choices.budget_cents;
        Ok(budget.zip(Some(models.database.usage_today()?.nanodollars)))
    });
    let (budget, spent) = today
        .await
        .inspect_err(|error| tracing::warn!(%error, "could not read what was spent today"))
        .ok()
        .flatten()?;
    let more = *MORE.lock().unwrap_or_else(PoisonError::into_inner);
    let limit = limit(budget * CENT, spent, more);
    (spent >= limit).then(|| Spent {
        limit: dollars(limit),
        spent: dollars(spent),
    })
}

/// The user goes on: the same amount once more, for today.
pub async fn allow_more(app: &AppHandle) {
    let today = blocking(app, |models: &Models| {
        let budget = Preferences::load(models)?.choices.budget_cents;
        Ok((
            budget.unwrap_or(0) * CENT,
            models.database.usage_today()?.nanodollars,
        ))
    });
    if let Ok((budget, spent)) = today.await {
        *MORE.lock().unwrap_or_else(PoisonError::into_inner) = Some((spent, spent + budget));
    }
}

/// What was allowed is for one day. The next one has begun if less was spent than
/// at that time.
fn limit(budget: u64, spent: u64, more: Option<(u64, u64)>) -> u64 {
    match more {
        Some((then, until)) if spent >= then => until.max(budget),
        _ => budget,
    }
}

fn dollars(nanodollars: u64) -> String {
    let cents = nanodollars.div_ceil(CENT);
    format!("${}.{:02}", cents / 100, cents % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_money_is_for_one_day() {
        let budget = 200 * CENT;
        assert_eq!(limit(budget, 0, None), budget);
        // They have said yes at $2.05.
        let more = Some((205 * CENT, 405 * CENT));
        assert_eq!(limit(budget, 300 * CENT, more), 405 * CENT);
        // The next morning.
        assert_eq!(limit(budget, 3 * CENT, more), budget);
        // They have raised the budget itself.
        assert_eq!(limit(1000 * CENT, 300 * CENT, more), 1000 * CENT);
    }

    #[test]
    fn money_is_written_as_people_do() {
        assert_eq!(dollars(0), "$0.00");
        assert_eq!(dollars(1), "$0.01");
        assert_eq!(dollars(205 * CENT), "$2.05");
    }
}
