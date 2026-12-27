use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use crate::{Result, StoreError};

/// Each entry upgrades the database by one version. Never change one that has
/// shipped; add another.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE setting (
        name TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) STRICT;
    CREATE TABLE usage (
        id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL DEFAULT (unixepoch()),
        task TEXT NOT NULL,
        provider TEXT NOT NULL,
        model TEXT NOT NULL,
        input_tokens INTEGER NOT NULL,
        output_tokens INTEGER NOT NULL,
        nanodollars INTEGER
    ) STRICT;
    CREATE INDEX usage_at ON usage (at);
",
    "
    CREATE TABLE task (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL DEFAULT (unixepoch()),
        request TEXT NOT NULL,
        mode TEXT NOT NULL,
        steps TEXT NOT NULL DEFAULT '[]',
        worked INTEGER,
        outcome TEXT NOT NULL DEFAULT ''
    ) STRICT;
    ALTER TABLE usage ADD COLUMN task_id INTEGER;
    CREATE INDEX usage_task ON usage (task_id);
",
    "
    CREATE TABLE lesson (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL DEFAULT (unixepoch()),
        is_way INTEGER NOT NULL,
        text TEXT NOT NULL UNIQUE
    ) STRICT;
",
];

/// Tasks in the history. The oldest make room for new ones.
const MOST_TASKS: u32 = 500;

/// Things that Sky-Dev has learned. The oldest ways to do something make room first.
const MOST_LESSONS: u32 = 200;

/// Settings, usage, the history of tasks and what was learned. Never holds a key.
pub struct Database(Mutex<Connection>);

/// The usage of one request to a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRecord {
    /// Empty if the user keeps no history: then nothing says what it was for.
    pub task: String,
    /// Which one in the history it was for, if there is one.
    pub task_id: Option<i64>,
    pub provider: String,
    pub model: String,
    /// Everything the model read, cached or not.
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// `None` if the price is not known. A billionth of a dollar is small
    /// enough to add up single tokens without rounding.
    pub nanodollars: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub requests: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub nanodollars: u64,
    /// Requests whose price is not known, and which `nanodollars` leaves out.
    pub unpriced_requests: u64,
}

/// A task in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastTask {
    pub id: i64,
    /// When it began, in seconds since 1970.
    pub at: i64,
    pub request: String,
    pub mode: String,
    pub steps: Vec<String>,
    /// `None` if Sky-Dev was closed in the middle of it.
    pub worked: Option<bool>,
    pub outcome: String,
    pub cost: Totals,
}

/// Something that Sky-Dev has learned for good.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptLesson {
    pub id: i64,
    /// When it was learned, in seconds since 1970.
    pub at: i64,
    /// How something is done. Otherwise it is about the user.
    pub is_way: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskTotal {
    pub task: String,
    #[serde(flatten)]
    pub totals: Totals,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        let version: usize = connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))?
            as usize;
        if version > MIGRATIONS.len() {
            return Err(StoreError::TooNew);
        }
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version) {
            let change = connection.transaction()?;
            change.execute_batch(migration)?;
            change.pragma_update(None, "user_version", index as u32 + 1)?;
            change.commit()?;
        }
        // What the user deletes is overwritten, and not only forgotten.
        connection.pragma_update(None, "secure_delete", true)?;
        Ok(Self(Mutex::new(connection)))
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        // SQLite undoes an unfinished change, so the data is intact after a
        // panic.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn setting<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let value: Option<String> = self
            .connection()
            .query_row("SELECT value FROM setting WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(value
            .map(|value| serde_json::from_str(&value))
            .transpose()?)
    }

    pub fn save_setting<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        self.connection().execute(
            "INSERT INTO setting (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            params![name, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    pub fn add_usage(&self, record: &UsageRecord) -> Result<()> {
        // The user may have deleted the history while the task goes on.
        self.connection().execute(
            "INSERT INTO usage
                 (task, provider, model, input_tokens, output_tokens, nanodollars, task_id)
             VALUES (CASE WHEN ?7 IS NULL OR EXISTS (SELECT 1 FROM task WHERE id = ?7)
                          THEN ?1 ELSE '' END,
                     ?2, ?3, ?4, ?5, ?6, (SELECT id FROM task WHERE id = ?7))",
            params![
                record.task,
                record.provider,
                record.model,
                signed(record.input_tokens),
                signed(record.output_tokens),
                record.nanodollars.map(signed),
                record.task_id,
            ],
        )?;
        Ok(())
    }

    /// When this day began, in the user's own time zone. The same number all day.
    pub fn today(&self) -> Result<i64> {
        let day = "SELECT unixepoch('now', 'localtime', 'start of day', 'utc')";
        Ok(self.connection().query_row(day, [], |row| row.get(0))?)
    }

    /// The day and the time where the user is, such as "Saturday, 26 December 2026,
    /// 21:05". Only the database knows the user's time zone.
    pub fn now_in_words(&self) -> Result<String> {
        let now = "SELECT strftime('%w', now), strftime('%d', now), strftime('%m', now),
                          strftime('%Y', now), strftime('%H:%M', now)
                   FROM (SELECT datetime('now', 'localtime') AS now)";
        let parts: [String; 5] = self.connection().query_row(now, [], |row| {
            Ok([
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ])
        })?;
        Ok(in_words(&parts))
    }

    /// Since midnight, in the user's own time zone.
    pub fn usage_today(&self) -> Result<Totals> {
        Ok(self.connection().query_row(
            &format!(
                "SELECT {TOTALS} FROM usage
                 WHERE at >= unixepoch('now', 'localtime', 'start of day', 'utc')"
            ),
            [],
            |row| totals(row, 0),
        )?)
    }

    /// The latest tasks, newest first.
    pub fn usage_by_task(&self, limit: u32) -> Result<Vec<TaskTotal>> {
        let connection = self.connection();
        let mut query = connection.prepare(&format!(
            "SELECT task, {TOTALS} FROM usage
             GROUP BY coalesce(task_id, task) ORDER BY max(id) DESC LIMIT ?1"
        ))?;
        let rows = query.query_map([limit], |row| {
            Ok(TaskTotal {
                task: row.get(0)?,
                totals: totals(row, 1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

impl Database {
    /// A task begins. Returns its number in the history.
    pub fn begin_task(&self, request: &str, mode: &str) -> Result<i64> {
        let connection = self.connection();
        connection.execute(
            "DELETE FROM task
             WHERE id NOT IN (SELECT id FROM task ORDER BY id DESC LIMIT ?1)",
            [MOST_TASKS - 1],
        )?;
        // What it has cost stays, because the budget depends on it, but not what it was.
        connection.execute(
            "UPDATE usage SET task = '', task_id = NULL
             WHERE task_id IS NOT NULL AND task_id NOT IN (SELECT id FROM task)",
            [],
        )?;
        connection.execute(
            "INSERT INTO task (request, mode) VALUES (?1, ?2)",
            [request, mode],
        )?;
        Ok(connection.last_insert_rowid())
    }

    /// Nothing happens if the user has wiped the history in the meantime.
    pub fn end_task(&self, id: i64, steps: &[String], worked: bool, outcome: &str) -> Result<()> {
        self.connection().execute(
            "UPDATE task SET steps = ?2, worked = ?3, outcome = ?4 WHERE id = ?1",
            params![id, serde_json::to_string(steps)?, worked, outcome],
        )?;
        Ok(())
    }

    /// The history, newest first.
    pub fn tasks(&self) -> Result<Vec<PastTask>> {
        let connection = self.connection();
        let mut query = connection.prepare(&format!(
            "SELECT task.id, task.at, request, mode, steps, worked, outcome, {COSTS}
             FROM task LEFT JOIN usage ON usage.task_id = task.id
             GROUP BY task.id ORDER BY task.id DESC"
        ))?;
        let rows = query.query_map([], |row| {
            Ok((
                row.get::<_, String>(4)?,
                PastTask {
                    id: row.get(0)?,
                    at: row.get(1)?,
                    request: row.get(2)?,
                    mode: row.get(3)?,
                    steps: Vec::new(),
                    worked: row.get(5)?,
                    outcome: row.get(6)?,
                    cost: totals(row, 7)?,
                },
            ))
        })?;
        rows.map(|row| -> Result<PastTask> {
            let (steps, task) = row?;
            let steps = serde_json::from_str(&steps)?;
            Ok(PastTask { steps, ..task })
        })
        .collect()
    }

    /// Takes away everything that says what the user has done. What it has cost
    /// stays, without a name: the budget depends on it.
    pub fn wipe_tasks(&self) -> Result<()> {
        Ok(self.connection().execute_batch(
            "DELETE FROM task; UPDATE usage SET task = '', task_id = NULL; VACUUM;",
        )?)
    }
}

impl Database {
    /// What was learned, the newest first.
    pub fn lessons(&self) -> Result<Vec<KeptLesson>> {
        let connection = self.connection();
        let mut query =
            connection.prepare("SELECT id, at, is_way, text FROM lesson ORDER BY id DESC")?;
        let rows = query.query_map([], |row| {
            Ok(KeptLesson {
                id: row.get(0)?,
                at: row.get(1)?,
                is_way: row.get(2)?,
                text: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets some lessons and keeps others, both or neither. Each new one says whether it
    /// is a way to do something.
    pub fn learn(&self, add: &[(bool, String)], forget: &[i64]) -> Result<()> {
        let mut connection = self.connection();
        let change = connection.transaction()?;
        for id in forget {
            change.execute("DELETE FROM lesson WHERE id = ?1", [id])?;
        }
        for (is_way, text) in add {
            change.execute(
                "INSERT OR IGNORE INTO lesson (is_way, text) VALUES (?1, ?2)",
                params![is_way, text],
            )?;
        }
        change.execute(
            "DELETE FROM lesson WHERE id NOT IN
                 (SELECT id FROM lesson ORDER BY is_way, id DESC LIMIT ?1)",
            [MOST_LESSONS],
        )?;
        Ok(change.commit()?)
    }

    pub fn forget_lessons(&self) -> Result<()> {
        Ok(self
            .connection()
            .execute_batch("DELETE FROM lesson; VACUUM;")?)
    }
}

/// The same as [`TOTALS`] for tasks that may have used no model.
const COSTS: &str = "count(usage.id), coalesce(sum(input_tokens), 0), \
                     coalesce(sum(output_tokens), 0), coalesce(sum(nanodollars), 0), \
                     count(usage.id) - count(nanodollars)";

const TOTALS: &str = "count(*), coalesce(sum(input_tokens), 0), coalesce(sum(output_tokens), 0), \
                      coalesce(sum(nanodollars), 0), count(*) - count(nanodollars)";

fn totals(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Totals> {
    let number = |offset| row.get::<_, i64>(first + offset).map(i64::unsigned_abs);
    Ok(Totals {
        requests: number(0)?,
        input_tokens: number(1)?,
        output_tokens: number(2)?,
        nanodollars: number(3)?,
        unpriced_requests: number(4)?,
    })
}

/// The day of the week from 0 for Sunday, the day, the month, the year and the time, each
/// as SQLite writes it.
fn in_words([week_day, day, month, year, time]: &[String; 5]) -> String {
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let number = |text: &str| text.parse::<usize>().unwrap_or_default();
    let week_day = DAYS.get(number(week_day)).unwrap_or(&"");
    let month = MONTHS.get(number(month).wrapping_sub(1)).unwrap_or(&"");
    format!("{week_day}, {} {month} {year}, {time}", number(day))
}

/// SQLite only has signed numbers.
fn signed(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> Database {
        Database::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn record(task: &str, nanodollars: Option<u64>) -> UsageRecord {
        UsageRecord {
            task: task.into(),
            provider: "test".into(),
            model: "model".into(),
            input_tokens: 100,
            output_tokens: 10,
            nanodollars,
            task_id: None,
        }
    }

    #[test]
    fn settings_are_replaced_and_missing_ones_are_none() {
        let database = database();
        assert_eq!(database.setting::<Vec<u8>>("list").unwrap(), None);
        database.save_setting("list", &vec![1, 2]).unwrap();
        database.save_setting("list", &vec![3]).unwrap();
        assert_eq!(database.setting("list").unwrap(), Some(vec![3]));
        assert!(matches!(
            database.setting::<String>("list"),
            Err(StoreError::Setting(_))
        ));
    }

    #[test]
    fn the_time_is_told_in_words() {
        let parts = ["6", "05", "12", "2026", "21:05"].map(str::to_owned);
        assert_eq!(in_words(&parts), "Saturday, 5 December 2026, 21:05");
        let now = database().now_in_words().unwrap();
        let words: Vec<&str> = now.split(' ').collect();
        assert_eq!(words.len(), 5, "{now}");
        assert!(words[0].ends_with("day,"), "{now}");
        assert!(words[3].starts_with("20"), "{now}");
    }

    #[test]
    fn usage_adds_up_by_day_and_by_task() {
        let database = database();
        assert_eq!(database.usage_today().unwrap(), Totals::default());
        for record in [
            record("one", Some(5)),
            record("two", None),
            record("one", Some(7)),
        ] {
            database.add_usage(&record).unwrap();
        }
        database
            .connection()
            .execute("UPDATE usage SET at = at - 172800 WHERE id = 1", [])
            .unwrap();

        let now: i64 = database
            .connection()
            .query_row("SELECT unixepoch()", [], |row| row.get(0))
            .unwrap();
        // The day on which the clocks go back has 25 hours.
        assert!((0..=25 * 3600).contains(&(now - database.today().unwrap())));
        let today = database.usage_today().unwrap();
        assert_eq!((today.requests, today.nanodollars), (2, 7));
        assert_eq!((today.input_tokens, today.output_tokens), (200, 20));
        assert_eq!(today.unpriced_requests, 1);

        let tasks = database.usage_by_task(10).unwrap();
        let summary: Vec<_> = tasks
            .iter()
            .map(|task| (&*task.task, task.totals.nanodollars))
            .collect();
        assert_eq!(summary, [("one", 12), ("two", 0)]);
        assert_eq!(database.usage_by_task(1).unwrap().len(), 1);
    }

    #[test]
    fn a_task_is_kept_with_its_steps_and_its_cost() {
        let database = database();
        let first = database.begin_task("Write to Ana", "control").unwrap();
        let second = database.begin_task("Write to Ana", "guide").unwrap();
        for nanodollars in [Some(5), Some(7), None] {
            let used = UsageRecord {
                task_id: Some(first),
                ..record("Write to Ana", nanodollars)
            };
            database.add_usage(&used).unwrap();
        }
        let steps = ["Click “New”".to_owned(), "Type “Hello”".to_owned()];
        database
            .end_task(first, &steps, true, "It is written.")
            .unwrap();

        let [newest, oldest] = &database.tasks().unwrap()[..] else {
            panic!("two tasks");
        };
        // Sky-Dev was closed in the middle of it.
        assert_eq!((newest.id, newest.worked), (second, None));
        assert_eq!((newest.cost.requests, newest.steps.len()), (0, 0));
        assert_eq!(
            (oldest.worked, &*oldest.outcome),
            (Some(true), "It is written.")
        );
        assert_eq!(
            (&*oldest.request, &*oldest.mode),
            ("Write to Ana", "control")
        );
        assert_eq!(oldest.steps, steps);
        assert_eq!((oldest.cost.requests, oldest.cost.nanodollars), (3, 12));
        assert_eq!(oldest.cost.unpriced_requests, 1);
        assert!(oldest.at > 1_700_000_000);
    }

    #[test]
    fn nothing_tells_what_was_done_once_the_history_is_gone() {
        let database = database();
        let id = database.begin_task("Look for a doctor", "control").unwrap();
        let used = UsageRecord {
            task_id: Some(id),
            ..record("Look for a doctor", Some(5))
        };
        database.add_usage(&used).unwrap();
        database.wipe_tasks().unwrap();
        assert!(database.tasks().unwrap().is_empty());
        // A task that still runs brings nothing back.
        database.add_usage(&used).unwrap();
        database.end_task(id, &[], true, "Found one.").unwrap();
        assert!(database.tasks().unwrap().is_empty());
        // The budget still counts it.
        assert_eq!(database.usage_today().unwrap().nanodollars, 10);
        let named = database.usage_by_task(10).unwrap();
        assert_eq!((named.len(), &*named[0].task), (1, ""));
    }

    #[test]
    fn the_oldest_tasks_make_room() {
        let database = database();
        // Nothing in the history is about this one.
        database.add_usage(&record("Voice", Some(1))).unwrap();
        for number in 0..MOST_TASKS + 5 {
            let request = number.to_string();
            let used = UsageRecord {
                task_id: Some(database.begin_task(&request, "preview").unwrap()),
                ..record(&request, Some(1))
            };
            database.add_usage(&used).unwrap();
        }
        let tasks = database.tasks().unwrap();
        assert_eq!(tasks.len(), MOST_TASKS as usize);
        assert_eq!(tasks.last().unwrap().request, "5");

        // Their beginnings are gone from the usage as well. What they have cost is not.
        let used = database.usage_by_task(u32::MAX).unwrap();
        let names: Vec<&str> = used.iter().map(|used| &*used.task).collect();
        assert_eq!(names.len(), MOST_TASKS as usize + 2);
        for gone in ["0", "1", "2", "3", "4"] {
            assert!(!names.contains(&gone), "{gone}");
        }
        for kept in ["5", "Voice"] {
            assert!(names.contains(&kept), "{kept}");
        }
        let nameless = used.iter().find(|used| used.task.is_empty()).unwrap();
        assert_eq!(nameless.totals.requests, 5);
        let everything = database.usage_today().unwrap();
        assert_eq!(everything.requests, u64::from(MOST_TASKS) + 6);
    }

    #[test]
    fn lessons_are_kept_replaced_and_forgotten() {
        let database = database();
        let words = || -> Vec<String> {
            let lessons = database.lessons().unwrap();
            lessons.into_iter().map(|lesson| lesson.text).collect()
        };
        let add = |is_way, text: &str| (is_way, text.to_owned());
        let first = [
            add(false, "Lives in Mysuru"),
            add(true, "Bills are in Mail"),
        ];
        database.learn(&first, &[]).unwrap();
        // Twice is once.
        database.learn(&first[..1], &[]).unwrap();
        assert_eq!(words(), ["Bills are in Mail", "Lives in Mysuru"]);
        let old = database.lessons().unwrap()[1].id;
        database
            .learn(&[add(false, "Lives in Hubli")], &[old])
            .unwrap();
        assert_eq!(words(), ["Lives in Hubli", "Bills are in Mail"]);

        // Ways make room before what is known about the user.
        let many: Vec<_> = (0..MOST_LESSONS)
            .map(|n| add(true, &n.to_string()))
            .collect();
        database.learn(&many, &[]).unwrap();
        assert_eq!(words().len(), MOST_LESSONS as usize);
        assert!(words().contains(&"Lives in Hubli".to_owned()));
        assert!(!words().contains(&"Bills are in Mail".to_owned()));
        database.forget_lessons().unwrap();
        assert!(words().is_empty());
    }

    #[test]
    fn data_survives_reopening_and_newer_data_is_refused() {
        let path = std::env::temp_dir().join(format!("sky-dev-{}.db", std::process::id()));
        Database::open(&path)
            .unwrap()
            .save_setting("kept", &true)
            .unwrap();
        let again = Database::open(&path).unwrap();
        assert_eq!(again.setting("kept").unwrap(), Some(true));
        again
            .connection()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        drop(again);
        assert!(matches!(Database::open(&path), Err(StoreError::TooNew)));
        std::fs::remove_file(&path).unwrap();
    }
}
