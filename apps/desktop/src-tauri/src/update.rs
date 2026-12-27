//! Newer versions of Sky-Dev. It asks GitHub for them once a day and offers what
//! it finds. Nothing is installed before the user says so.
//!
//! An update has to be signed with the key that belongs to the public one in
//! `tauri.conf.json`, and for exactly the version that was announced. Whoever
//! can change what GitHub answers can neither slip in another program nor bring
//! back an old version.

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};
use tokio::time::sleep;

use crate::{
    agent,
    models::{ModelsError, Result, blocking},
    panel,
    preferences::Preferences,
    tray,
    voice::{self, Woken},
};

/// Looks for a newer version right after the start, and installs it. Whoever
/// writes this has asked for it already.
pub const AT_ONCE: &str = "--update";

const SETTING: &str = "updates";
const ASKED_EVENT: &str = "update-asked";
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// The start itself has enough to do.
const TIME_TO_START: Duration = Duration::from_secs(60);
/// Nobody counts the hours while a computer sleeps, so it is often asked whether
/// a day is over.
const NOW_AND_THEN: Duration = Duration::from_secs(60 * 60);
const TIME_TO_ANSWER: Duration = Duration::from_secs(30);
const LONGEST_DOWNLOAD: Duration = Duration::from_secs(60 * 60);
/// Before the app closes, the page says that it opens again.
const TIME_TO_READ: Duration = Duration::from_millis(1500);
const LONGEST_NOTES: usize = 10_000;

/// What is known about a newer version, and what is being done about it.
#[derive(Default)]
pub struct Updates(Mutex<State>);

#[derive(Default)]
struct State {
    found: Option<Update>,
    /// It is downloaded, and waits for a task to end.
    package: Option<Vec<u8>>,
    work: Work,
    put_off: Option<PutOff>,
}

/// A version that the card does not offer for a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PutOff {
    version: String,
    /// In seconds since 1970.
    since: u64,
}

impl PutOff {
    fn holds(&self, version: &str, now: u64) -> bool {
        let until = self.since.saturating_add(A_DAY.as_secs());
        self.version == version && (self.since..until).contains(&now)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Work {
    #[default]
    Nothing,
    Looking,
    Downloading {
        received: u64,
        size: Option<u64>,
    },
    Installing,
}

/// The same in words for the pages.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    /// This copy cannot update itself: it does not know whose signature to
    /// trust.
    Off,
    /// Nothing newer is known.
    None {
        /// When Sky-Dev has looked last, in seconds since 1970.
        checked: Option<u64>,
        /// There was a newer version, but its signature is wrong.
        refused: bool,
    },
    Checking,
    Ready {
        version: String,
        notes: String,
    },
    Downloading {
        version: String,
        percent: Option<u64>,
    },
    Installing {
        version: String,
    },
}

/// What is remembered until the next start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Remembered {
    /// In seconds since 1970.
    checked: Option<u64>,
    /// There was a newer version then.
    found: bool,
    /// There was one, but its signature was wrong.
    refused: bool,
    /// An update was about to be installed.
    installs: bool,
    put_off: Option<PutOff>,
}

/// Asks for newer versions as long as the app runs, once a day.
pub fn watch(app: &AppHandle) {
    if is_off(app) {
        tracing::info!("this copy cannot update itself");
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Ok(Remembered { put_off, .. }) = remembered(&app).await {
            state(&app).put_off = put_off;
        }
        if std::env::args().any(|argument| argument == AT_ONCE) {
            let updated = match look(&app).await {
                Ok(()) if state(&app).found.is_some() => install(&app).await,
                looked => looked,
            };
            if let Err(error) = updated {
                tracing::warn!(%error, "could not update right after the start");
            }
        }
        sleep(TIME_TO_START).await;
        loop {
            // Nobody has asked, so nobody is told if it fails.
            if is_due(&app).await {
                let _ = look(&app).await;
            }
            sleep(NOW_AND_THEN).await;
        }
    });
}

/// Whether the app was opened by an update that the user has just asked for.
/// Only true once.
pub fn has_just_updated(app: &AppHandle) -> bool {
    let models = app.state::<crate::models::Models>();
    let database = &models.database;
    let before: Remembered = database.setting(SETTING).ok().flatten().unwrap_or_default();
    let installs = before.installs;
    if installs {
        let after = Remembered {
            installs: false,
            ..before
        };
        if let Err(error) = database.save_setting(SETTING, &after) {
            tracing::warn!(%error, "could not note that the update is done");
        }
    }
    installs
}

/// The version that the card offers.
pub fn offered(app: &AppHandle) -> Option<String> {
    let state = state(app);
    let version = &state.found.as_ref()?.version;
    let put_off = state.put_off.as_ref();
    let is_put_off = put_off.is_some_and(|put_off| put_off.holds(version, seconds_now()));
    (!is_put_off).then(|| version.clone())
}

/// The newer version that is known, if there is one.
pub fn newer(app: &AppHandle) -> Option<String> {
    let state = state(app);
    state.found.as_ref().map(|found| found.version.clone())
}

/// The user has chosen it in the menu of the tray icon. So the card shows it, whatever
/// else is there.
pub fn offer_now(app: &AppHandle) {
    state(app).put_off = None;
    let own = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = remember(&own, |remembered| remembered.put_off = None).await;
    });
    voice::wake(app, Woken::ByHand);
    if let Err(error) = app.emit_to(panel::LABEL, ASKED_EVENT, ()) {
        tracing::warn!(%error, "could not tell the card to offer the update");
    }
}

/// Whether this app is about to be replaced by a newer one. Nothing may begin then.
pub fn is_installing(app: &AppHandle) -> bool {
    state(app).work == Work::Installing
}

#[tauri::command]
pub async fn update_status(app: AppHandle) -> Result<Status> {
    if is_off(&app) {
        return Ok(Status::Off);
    }
    let Remembered {
        checked, refused, ..
    } = remembered(&app).await?;
    let state = state(&app);
    let found = state.found.as_ref();
    let found = found.map(|found| (&*found.version, found.body.as_deref().unwrap_or_default()));
    Ok(describe(state.work, found, checked, refused))
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<Status> {
    if !is_off(&app) {
        look(&app).await?;
    }
    update_status(app).await
}

/// Downloads the update, installs it and opens the new version. It only returns
/// if that did not work.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<()> {
    install(&app).await
}

#[tauri::command]
pub async fn put_off_update(app: AppHandle) -> Result<()> {
    let put_off = {
        let mut state = state(&app);
        let version = state.found.as_ref().map(|found| found.version.clone());
        let since = seconds_now();
        state.put_off = version.map(|version| PutOff { version, since });
        state.put_off.clone()
    };
    remember(&app, |remembered| remembered.put_off = put_off).await
}

fn state(app: &AppHandle) -> MutexGuard<'_, State> {
    let updates = app.state::<Updates>().inner();
    updates.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Without a public key, no signature could be right.
fn is_off(app: &AppHandle) -> bool {
    let settings = app.config().plugins.0.get("updater");
    let key = settings.and_then(|settings| settings.get("pubkey"));
    key.and_then(|key| key.as_str()).is_none_or(str::is_empty)
}

fn describe(
    work: Work,
    found: Option<(&str, &str)>,
    checked: Option<u64>,
    refused: bool,
) -> Status {
    let Some((version, notes)) = found else {
        return match work {
            Work::Looking => Status::Checking,
            _ => Status::None { checked, refused },
        };
    };
    let version = version.to_owned();
    match work {
        Work::Nothing => Status::Ready {
            version,
            notes: notes.chars().take(LONGEST_NOTES).collect(),
        },
        Work::Looking => Status::Checking,
        Work::Downloading { received, size } => Status::Downloading {
            version,
            percent: size
                .filter(|size| *size > 0)
                .map(|size| (received * 100 / size).min(100)),
        },
        Work::Installing => Status::Installing { version },
    }
}

async fn remembered(app: &AppHandle) -> Result<Remembered> {
    blocking(app, |models| {
        Ok(models.database.setting(SETTING)?.unwrap_or_default())
    })
    .await
}

async fn remember(
    app: &AppHandle,
    change: impl FnOnce(&mut Remembered) + Send + 'static,
) -> Result<()> {
    blocking(app, move |models| {
        let mut remembered = models.database.setting(SETTING)?.unwrap_or_default();
        change(&mut remembered);
        Ok(models.database.save_setting(SETTING, &remembered)?)
    })
    .await
}

/// Whether it is time to look by itself. Before the user has allowed Sky-Dev
/// anything, it asks nobody about anything.
async fn is_due(app: &AppHandle) -> bool {
    let asked = blocking(app, |models| {
        let preferences = Preferences::load(models)?;
        let wanted = preferences.allowed && preferences.choices.looks_for_updates;
        let remembered: Remembered = models.database.setting(SETTING)?.unwrap_or_default();
        Ok(wanted.then_some(remembered))
    });
    let knows_one = state(app).found.is_some();
    let asked = asked.await.ok().flatten();
    asked.is_some_and(|remembered| is_time(seconds_now(), &remembered, knows_one))
}

fn is_time(now: u64, remembered: &Remembered, knows_one: bool) -> bool {
    // It was found before the last start, and has to be found again.
    if remembered.found && !knows_one {
        return true;
    }
    // A clock that was put back would stop this for a long time.
    remembered
        .checked
        .is_none_or(|checked| now < checked || now - checked >= A_DAY.as_secs())
}

fn seconds_now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

/// Asks whether there is a newer version.
async fn look(app: &AppHandle) -> Result<()> {
    {
        let mut state = state(app);
        if state.work != Work::Nothing {
            return Ok(());
        }
        state.work = Work::Looking;
    }
    let answer = ask(app).await;
    let version = {
        let mut state = state(app);
        state.work = Work::Nothing;
        let found = answer.map_err(|error| told(&error))?;
        let version = found.as_ref().map(|found| found.version.clone());
        if version != state.found.as_ref().map(|known| known.version.clone()) {
            state.package = None;
        }
        state.found = found;
        version
    };
    tracing::info!(newer = version.as_deref(), "looked for a newer version");
    tray::renew(app);
    let found = version.is_some();
    remember(app, move |remembered| {
        remembered.checked = Some(seconds_now());
        remembered.found = found;
        remembered.refused = false;
    })
    .await
}

async fn ask(app: &AppHandle) -> std::result::Result<Option<Update>, Error> {
    let own = app.clone();
    let updater = app
        .updater_builder()
        .timeout(TIME_TO_ANSWER)
        // Windows would keep showing the icon of an app that has just ended. By
        // itself the updater also hides all windows here. But Windows may refuse to
        // start the installer, and then somebody has to say so.
        .on_before_exit(move || tray::set_visible(&own, false))
        .build()?;
    updater.check().await
}

async fn install(app: &AppHandle) -> Result<()> {
    if agent::is_at_work(app) {
        return Err(ModelsError::Told(
            "A task is running. Wait until it has ended, or stop it. Then update.".to_owned(),
        ));
    }
    let update = {
        let mut state = state(app);
        if state.work != Work::Nothing {
            return Err(ModelsError::Told(
                "The update is already on its way.".to_owned(),
            ));
        }
        let update = state.found.clone();
        let update =
            update.ok_or_else(|| ModelsError::Told("Look for updates first.".to_owned()))?;
        state.work = Work::Downloading {
            received: 0,
            size: None,
        };
        update
    };
    let result = download_and_install(app, update).await;
    state(app).work = Work::Nothing;
    result
}

async fn download_and_install(app: &AppHandle, mut update: Update) -> Result<()> {
    let ready = state(app).package.take();
    let package = match ready {
        Some(package) => package,
        None => {
            update.timeout = Some(LONGEST_DOWNLOAD);
            let progress = |received: usize, size: Option<u64>| {
                if let Work::Downloading {
                    received: all,
                    size: whole,
                } = &mut state(app).work
                {
                    *all += received as u64;
                    *whole = size;
                }
            };
            match update.download(progress, || {}).await {
                Ok(package) => package,
                Err(error) => return Err(failed(app, error).await),
            }
        }
    };
    // From here on no task begins, see `is_installing`. But one may have in the
    // meantime.
    state(app).work = Work::Installing;
    if agent::is_at_work(app) {
        state(app).package = Some(package);
        return Err(ModelsError::Told(
            "A task has started in the meantime. The update is downloaded: press the button again when the task has ended.".to_owned(),
        ));
    }
    tracing::info!(version = %update.version, "installing an update");
    remember(app, |remembered| remembered.installs = true).await?;
    sleep(TIME_TO_READ).await;
    // On Windows the installer closes this app and opens the new one, so this
    // never returns if it worked.
    let installed = tauri::async_runtime::spawn_blocking(move || update.install(package)).await;
    match installed {
        Ok(Ok(())) => app.restart(),
        Ok(Err(error)) => {
            tray::set_visible(app, true);
            let _ = remember(app, |remembered| remembered.installs = false).await;
            Err(failed(app, error).await)
        }
        Err(_) => Err(ModelsError::Interrupted),
    }
}

/// An update with a wrong signature is none, so it is not offered again. When
/// Sky-Dev looks tomorrow, there may be a good one.
async fn failed(app: &AppHandle, error: Error) -> ModelsError {
    let message = told(&error);
    if has_wrong_signature(&error) {
        state(app).found = None;
        tray::renew(app);
        let _ = remember(app, |remembered| {
            remembered.found = false;
            remembered.refused = true;
        })
        .await;
    }
    message
}

fn has_wrong_signature(error: &Error) -> bool {
    matches!(
        error,
        Error::Minisign(_)
            | Error::Base64(_)
            | Error::SignatureUtf8(_)
            | Error::SignedVersionMismatch { .. }
            | Error::MissingSignedVersion
    )
}

/// What went wrong, in words for the user.
fn told(error: &Error) -> ModelsError {
    tracing::warn!(%error, "could not update");
    let message = match error {
        Error::ReleaseNotFound => {
            "Nobody can say right now whether there is a newer version. Try again later."
        }
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => {
            "There is a newer version, but not for this kind of computer yet. Try again later."
        }
        Error::Reqwest(_) | Error::Network(_) => {
            "Sky-Dev could not reach GitHub. Check your internet connection, then try again."
        }
        error if has_wrong_signature(error) => {
            "The signature of the update is wrong, so it was not installed. It may not come from the makers of Sky-Dev. Try again tomorrow, and do not install it by hand."
        }
        Error::Io(_) if cfg!(windows) => {
            "Windows did not start the installer, so nothing has changed. Smart App Control or your antivirus program may have blocked it. Look at what they say about it, then try again."
        }
        _ => {
            "The update could not be installed. Restart your computer, then try again. If it still fails, install the newest version by hand."
        }
    };
    ModelsError::Told(message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_hear_what_is_going_on() {
        let found = Some(("1.2.3", "Faster.\nSafer."));
        let version = || "1.2.3".to_owned();
        let nothing = Status::None {
            checked: Some(7),
            refused: true,
        };
        let loading = |received, size| Work::Downloading { received, size };
        for (work, found, status) in [
            (Work::Nothing, None, nothing),
            (Work::Looking, None, Status::Checking),
            (Work::Looking, found, Status::Checking),
            (
                Work::Nothing,
                found,
                Status::Ready {
                    version: version(),
                    notes: "Faster.\nSafer.".to_owned(),
                },
            ),
            (
                loading(1, Some(3)),
                found,
                Status::Downloading {
                    version: version(),
                    percent: Some(33),
                },
            ),
            (
                loading(9, Some(3)),
                found,
                Status::Downloading {
                    version: version(),
                    percent: Some(100),
                },
            ),
            (
                loading(9, Some(0)),
                found,
                Status::Downloading {
                    version: version(),
                    percent: None,
                },
            ),
            (
                Work::Installing,
                found,
                Status::Installing { version: version() },
            ),
        ] {
            assert_eq!(describe(work, found, Some(7), true), status, "{work:?}");
        }
        let long = "é".repeat(LONGEST_NOTES + 1);
        let found = Some(("1", &*long));
        let Status::Ready { notes, .. } = describe(Work::Nothing, found, None, false) else {
            panic!("there is a newer version");
        };
        assert_eq!(notes.chars().count(), LONGEST_NOTES);
    }

    #[test]
    fn it_looks_once_a_day() {
        let day = A_DAY.as_secs();
        let now = 1_800_000_000;
        let checked = |checked| Remembered {
            checked,
            ..Remembered::default()
        };
        let found = Remembered {
            found: true,
            ..checked(Some(now - 10))
        };
        for (remembered, knows_one, is_due) in [
            (checked(None), false, true),
            (checked(Some(now - 10)), false, false),
            (checked(Some(now - day)), false, true),
            // Somebody has put the clock back.
            (checked(Some(now + 10 * day)), false, true),
            // The app has been restarted since.
            (found.clone(), false, true),
            (found, true, false),
        ] {
            assert_eq!(
                is_time(now, &remembered, knows_one),
                is_due,
                "{remembered:?}"
            );
        }
    }

    #[test]
    fn a_version_is_put_off_for_a_day() {
        let day = A_DAY.as_secs();
        let since = 1_800_000_000;
        let put_off = PutOff {
            version: "1.2.3".to_owned(),
            since,
        };
        for (version, now, holds) in [
            ("1.2.3", since, true),
            ("1.2.3", since + day - 1, true),
            ("1.2.3", since + day, false),
            ("1.2.4", since, false),
            // Somebody has put the clock back.
            ("1.2.3", since - 1, false),
        ] {
            assert_eq!(put_off.holds(version, now), holds, "{version} at {now}");
        }
    }
}
