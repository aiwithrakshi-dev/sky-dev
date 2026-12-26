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
    agent,
    models::{Models, ModelsError, Result, blocking},
    preferences::{Choices, ModeName, Preferences},
};

/// The way of working for something that needed no work. Also in ipc.ts.
const TALK: &str = "talk";
/// Where the pictures of tasks are, if the user wants them kept.
const PICTURES: &str = "task-pictures";
/// Of so many tasks. They are large.
const MOST_TASKS_WITH_PICTURES: usize = 20;
/// A billionth of a dollar is what the usage is counted in.
const CENT: u64 = 10_000_000;

/// What the user has allowed beyond their budget.
static MORE: Mutex<Option<More>> = Mutex::new(None);

#[derive(Debug, Clone, Copy)]
struct More {
    /// It is for this day.
    day: i64,
    /// What the budget was then. A new one is a new decision.
    budget: u64,
    /// How much may be spent on that day.
    until: u64,
}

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

/// Notes something that was only talked about. Returns its number.
pub async fn add_talk(
    app: &AppHandle,
    choices: &Choices,
    said: &str,
    answered: &str,
) -> Option<i64> {
    if !choices.keeps_history {
        return None;
    }
    let (said, answered) = (said.to_owned(), answered.to_owned());
    blocking(app, move |models| {
        let id = models.database.begin_task(&said, TALK)?;
        models.database.end_task(id, &[], true, &answered)?;
        Ok(id)
    })
    .await
    .inspect_err(|error| tracing::warn!(%error, "could not note what was talked about"))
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
    // What was said lately goes along with the next request, so it is a history too.
    agent::talk::forget(&app);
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
    let (budget, spent, day) = blocking(app, budget_today)
        .await
        .inspect_err(|error| tracing::warn!(%error, "could not read what was spent today"))
        .ok()
        .flatten()?;
    let more = *MORE.lock().unwrap_or_else(PoisonError::into_inner);
    let limit = limit(budget, day, more);
    (spent >= limit).then(|| Spent {
        limit: dollars(limit),
        spent: dollars(spent),
    })
}

/// The user goes on: the same amount once more, for today.
pub async fn allow_more(app: &AppHandle) {
    // Without a budget nobody asks.
    if let Ok(Some((budget, spent, day))) = blocking(app, budget_today).await {
        *MORE.lock().unwrap_or_else(PoisonError::into_inner) = Some(More {
            day,
            budget,
            until: spent + budget,
        });
    }
}

/// The budget, what was spent today, and which day it is. `None` without a
/// budget.
fn budget_today(models: &Models) -> Result<Option<(u64, u64, i64)>> {
    let Some(cents) = Preferences::load(models)?.choices.budget_cents else {
        return Ok(None);
    };
    let spent = models.database.usage_today()?.nanodollars;
    Ok(Some((cents * CENT, spent, models.database.today()?)))
}

fn limit(budget: u64, today: i64, more: Option<More>) -> u64 {
    match more {
        Some(more) if more.day == today && more.budget == budget => more.until,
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
    fn more_money_is_for_one_day_and_one_budget() {
        let (today, tomorrow) = (1_766_687_400, 1_766_773_800);
        let budget = 200 * CENT;
        assert_eq!(limit(budget, today, None), budget);
        // They have said yes at $2.05.
        let more = Some(More {
            day: today,
            budget,
            until: 405 * CENT,
        });
        assert_eq!(limit(budget, today, more), 405 * CENT);
        assert_eq!(limit(budget, tomorrow, more), budget);
        // They have changed the budget since.
        for changed in [100 * CENT, 1000 * CENT] {
            assert_eq!(limit(changed, today, more), changed);
        }
    }

    #[test]
    fn money_is_written_as_people_do() {
        assert_eq!(dollars(0), "$0.00");
        assert_eq!(dollars(1), "$0.01");
        assert_eq!(dollars(205 * CENT), "$2.05");
    }
}
