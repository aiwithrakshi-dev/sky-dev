//! What Sky-Dev has done, for the user to look up, and what today may cost.
//! Everything stays on this computer.

use std::{
    fs,
    io::{ErrorKind, Write},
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

/// Takes away the tasks that are older than the user wants.
pub fn forget_the_old(models: &Models) {
    let forgotten = Preferences::load(models).and_then(|preferences| {
        if let Some(days) = preferences.choices.history_days {
            models.database.forget_tasks_before(days)?;
        }
        Ok(())
    });
    if let Err(error) = forgotten {
        tracing::warn!(%error, "could not forget the old tasks");
    }
}

/// Saves the history as a table in the folder for downloads. Returns where it is.
#[tauri::command]
pub async fn export_history(app: AppHandle) -> Result<String> {
    save_table(&app, "tasks", |models| {
        let mut table = Table::new(&[
            "Began", "Request", "Way", "Seconds", "Steps", "Finished", "Outcome", "Dollars",
        ]);
        for task in models.database.tasks()? {
            let finished = match task.worked {
                Some(true) => "yes",
                Some(false) => "no",
                None => "",
            };
            table.add(&[
                &models.database.local_time(Some(task.at))?,
                &task.request,
                &task.mode,
                &task.seconds.map(|it| it.to_string()).unwrap_or_default(),
                &task.steps.join("\n"),
                finished,
                &task.outcome,
                &exactly(task.cost.nanodollars),
            ]);
        }
        Ok(table)
    })
    .await
}

/// The same for what each task has cost.
#[tauri::command]
pub async fn export_usage(app: AppHandle) -> Result<String> {
    save_table(&app, "usage", |models| {
        let mut table = Table::new(&[
            "Task",
            "Requests",
            "Tokens read",
            "Tokens written",
            "Dollars",
        ]);
        for one in models.database.usage_by_task(u32::MAX)? {
            let totals = one.totals;
            table.add(&[
                if one.task.is_empty() {
                    "Other"
                } else {
                    &one.task
                },
                &totals.requests.to_string(),
                &totals.input_tokens.to_string(),
                &totals.output_tokens.to_string(),
                &exactly(totals.nanodollars),
            ]);
        }
        Ok(table)
    })
    .await
}

fn exactly(nanodollars: u64) -> String {
    format!(
        "{}.{:06}",
        nanodollars / (100 * CENT),
        nanodollars % (100 * CENT) / 1000
    )
}

async fn save_table(
    app: &AppHandle,
    what: &'static str,
    fill: impl FnOnce(&Models) -> Result<Table> + Send + 'static,
) -> Result<String> {
    let failed = |error: &dyn std::fmt::Display| {
        tracing::warn!(%error, "could not save a table");
        ModelsError::Told(
            "The table could not be saved in your folder for downloads. Free some space on your disk, then try again.".to_owned(),
        )
    };
    let folder = app.path().download_dir().map_err(|error| failed(&error))?;
    blocking(app, move |models| {
        let table = fill(models)?;
        let day = models.database.local_time(None)?;
        let day = day.split(' ').next().unwrap_or_default().to_owned();
        // Nothing that is there already is lost.
        let names = (1..1000).map(|count| match count {
            1 => format!("Sky-Dev {what} {day}.csv"),
            _ => format!("Sky-Dev {what} {day} ({count}).csv"),
        });
        for name in names {
            let file = folder.join(&name);
            let made = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&file);
            match made {
                Ok(mut made) => {
                    made.write_all(table.text().as_bytes())
                        .map_err(|error| failed(&error))?;
                    return Ok(file.display().to_string());
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(failed(&error)),
            }
        }
        Err(failed(&"there are too many of them"))
    })
    .await
}

/// A table that every program for tables can open.
struct Table(String);

impl Table {
    fn new(titles: &[&str]) -> Self {
        // Without this mark, Excel takes the letters of Hindi for something else.
        let mut table = Self("\u{feff}".to_owned());
        table.add(titles);
        table
    }

    fn add(&mut self, cells: &[&str]) {
        let cells: Vec<_> = cells.iter().map(|cell| Self::cell(cell)).collect();
        self.0.push_str(&cells.join(","));
        self.0.push_str("\r\n");
    }

    /// A program would work out a text that begins like a formula. Some of it may come from
    /// a web page, so it stays a text.
    fn cell(text: &str) -> String {
        let is_formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
        let mark = if is_formula { "'" } else { "" };
        format!("\"{mark}{}\"", text.replace('"', "\"\""))
    }

    fn text(&self) -> &str {
        &self.0
    }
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

/// What today has cost, and of how much, in words for the user.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Today {
    spent: String,
    /// `None` without a budget.
    limit: Option<String>,
    /// How much of the budget is used, from 0 to 1.
    part: f64,
}

pub fn today(models: &Models) -> Result<Today> {
    let Some((budget, spent, day)) = budget_today(models)? else {
        let spent = models.database.usage_today()?.nanodollars;
        return Ok(Today {
            spent: dollars(spent),
            limit: None,
            part: 0.0,
        });
    };
    let more = *MORE.lock().unwrap_or_else(PoisonError::into_inner);
    let limit = limit(budget, day, more);
    Ok(Today {
        spent: dollars(spent),
        limit: Some(dollars(limit)),
        part: (spent as f64 / limit.max(1) as f64).min(1.0),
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
    fn a_table_keeps_what_was_said_and_works_nothing_out() {
        let mut table = Table::new(&["Request", "Outcome"]);
        table.add(&["Say \"hi\", twice", "=1+1"]);
        assert_eq!(
            table.text(),
            "\u{feff}\"Request\",\"Outcome\"\r\n\"Say \"\"hi\"\", twice\",\"'=1+1\"\r\n"
        );
        assert_eq!(exactly(1_234_500_000), "1.234500");
    }

    #[test]
    fn money_is_written_as_people_do() {
        assert_eq!(dollars(0), "$0.00");
        assert_eq!(dollars(1), "$0.01");
        assert_eq!(dollars(205 * CENT), "$2.05");
    }
}
