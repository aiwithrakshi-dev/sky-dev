//! Coming up: after the user has signed in, or when they open the app.
//!
//! Right after a restart, everything on a computer is slow, and each window takes seconds.
//! Whoever is impatient opens Sky-Dev once more meanwhile. That is kept until everything is
//! there: before that, it knows neither the settings nor the voice of the user.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;
use tokio::time::sleep;

use crate::{
    menu,
    models::{Models, Result},
    preferences::{AT_LOGIN, Preferences},
    settings_window, tray,
};

/// Whether the user wants Sky-Dev to start when they sign in. Kept here because the entry of
/// the system does not stay: installing another version by hand takes it away.
const SETTING: &str = "starts-at-login";
/// The windows that nobody waits for come later after a restart, when others are done.
const LATER: Duration = Duration::from_secs(15);

static IS_READY: AtomicBool = AtomicBool::new(false);
static IS_WANTED: AtomicBool = AtomicBool::new(false);

/// Whether everything is there that opening Sky-Dev takes. If not, it opens as soon as it is.
pub fn is_ready_to_open() -> bool {
    if IS_READY.load(Ordering::Acquire) {
        return true;
    }
    IS_WANTED.store(true, Ordering::Release);
    // It may have become ready in between, and nobody looks at the wish any more then.
    IS_READY.load(Ordering::Acquire)
}

/// Everything is there from here on. Returns whether somebody has opened it meanwhile.
pub fn is_ready() -> bool {
    IS_READY.store(true, Ordering::Release);
    IS_WANTED.swap(false, Ordering::AcqRel)
}

/// Creates the windows that are hidden at first.
pub fn create_the_others(app: &AppHandle, at_login: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Without this window, the icon has a menu of the system.
        if cfg!(windows)
            && let Err(error) = menu::create(&app)
        {
            tracing::warn!(%error, "could not create the menu of the tray icon");
            menu::has_failed();
            tray::renew(&app);
        }
        if at_login {
            sleep(LATER).await;
        }
        settings_window::be_there(&app).await;
        tracing::info!("every window is there");
    });
}

/// What is to be done about the entry of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    IsRight,
    /// It is missing, or starts something else.
    HasToBeMade,
}

/// `wish` is what the user has chosen, if they have. `is_right` says that there is an entry
/// and that it starts this app.
fn entry(wish: Option<bool>, is_set_up: bool, is_right: bool, is_switched_off: bool) -> Entry {
    // Whoever has not begun to use it yet has not asked for anything.
    let is_wanted = wish.unwrap_or(is_set_up);
    if is_wanted && !is_right && !is_switched_off {
        Entry::HasToBeMade
    } else {
        Entry::IsRight
    }
}

/// Remembers what the user has chosen.
pub fn remember(models: &Models, starts: bool) -> Result<()> {
    Ok(models.database.save_setting(SETTING, &starts)?)
}

/// Makes sure that Sky-Dev starts the next time the user signs in, if they want that.
pub fn keep_the_entry(app: &AppHandle) {
    // A version that is being worked on is not the one to start.
    if cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = keep(&app) {
            tracing::warn!(%error, "could not look after what starts at login");
        }
    });
}

fn keep(app: &AppHandle) -> Result<()> {
    let models = app.state::<Models>();
    let wish = models.database.setting(SETTING)?;
    let is_set_up = Preferences::load(&models)?.allowed;
    let (is_right, is_switched_off) = look(app);
    let entry = entry(wish, is_set_up, is_right, is_switched_off);
    tracing::info!(?wish, is_right, is_switched_off, "what starts at login");
    if entry == Entry::HasToBeMade {
        match app.autolaunch().enable() {
            Ok(()) => tracing::info!("Sky-Dev starts at login again"),
            Err(error) => tracing::warn!(%error, "could not make it start at login"),
        }
    }
    Ok(())
}

#[cfg(windows)]
fn look(app: &AppHandle) -> (bool, bool) {
    let entry = sky_platform_windows::login_entry(&app.package_info().name);
    let own = std::env::current_exe().unwrap_or_default();
    let is_right = entry
        .command
        .is_some_and(|command| starts_us(&command, &own.to_string_lossy()));
    (is_right, entry.is_switched_off)
}

/// A Mac keeps the entry when another version is installed.
#[cfg(not(windows))]
fn look(app: &AppHandle) -> (bool, bool) {
    (app.autolaunch().is_enabled().unwrap_or(true), false)
}

/// Whether a command runs the app at this place, and tells it that nobody has opened it.
#[cfg_attr(not(windows), allow(dead_code))]
fn starts_us(command: &str, own: &str) -> bool {
    let command = command.to_lowercase();
    !own.is_empty() && command.contains(&own.to_lowercase()) && command.contains(AT_LOGIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_at_login_unless_somebody_does_not_want_that() {
        use Entry::{HasToBeMade, IsRight};
        for (wish, is_set_up, is_right, is_switched_off, expected) in [
            // An installer has taken it away.
            (Some(true), true, false, false, HasToBeMade),
            (None, true, false, false, HasToBeMade),
            (Some(true), true, true, false, IsRight),
            // They have turned it off, here or in the settings of Windows.
            (Some(false), true, false, false, IsRight),
            (Some(true), true, false, true, IsRight),
            (None, true, false, true, IsRight),
            // They have only just installed it.
            (None, false, false, false, IsRight),
        ] {
            let made = entry(wish, is_set_up, is_right, is_switched_off);
            assert_eq!(
                made, expected,
                "{wish:?} {is_set_up} {is_right} {is_switched_off}"
            );
        }
    }

    #[test]
    fn an_entry_for_another_place_is_not_right() {
        let own = r"C:\Users\Ana\AppData\Local\Sky-Dev\sky-dev.exe";
        assert!(starts_us(&format!("\"{own}\" --at-login"), own));
        assert!(starts_us(
            &format!("{} --at-login", own.to_uppercase().to_lowercase()),
            own
        ));
        assert!(!starts_us(own, own));
        assert!(!starts_us(r#""C:\Old\sky-dev.exe" --at-login"#, own));
    }

    #[test]
    fn whoever_opens_it_too_early_is_not_forgotten() {
        assert!(!is_ready_to_open());
        assert!(is_ready());
        assert!(is_ready_to_open());
        assert!(!is_ready());
    }
}
