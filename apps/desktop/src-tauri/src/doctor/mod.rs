//! Checks that everything Sky-Dev needs from the system works on this
//! computer.

mod capture;
pub mod controls;
pub mod microphone;
mod overlay;
mod self_test;
mod shortcut;
mod speech;
mod stop;

use serde::Serialize;
use sky_platform::{Permission, PermissionStatus, PlatformError};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

pub use controls::TestPageState;
pub use self_test::requested as self_test_requested;
pub use self_test::run as run_self_test;

use crate::{platform::System, voice};

/// Held by whatever is using the mouse, keyboard and screen: a check or a
/// task.
#[derive(Default)]
pub struct Turn(pub Mutex<()>);

/// What one check found, in words the user can act on.
#[derive(Debug, Serialize)]
pub struct Report {
    passed: bool,
    summary: String,
    items: Vec<Item>,
    pictures: Vec<Picture>,
}

#[derive(Debug, Serialize)]
struct Item {
    label: String,
    detail: String,
    passed: bool,
}

#[derive(Debug, Serialize)]
struct Picture {
    label: String,
    /// A `data:` address. It never leaves this computer.
    source: String,
}

impl Item {
    fn new(label: impl Into<String>, passed: bool, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: detail.into(),
            passed,
        }
    }
}

impl Report {
    /// Passes if every item does. `failed` says what to do next.
    fn new(items: Vec<Item>, passed: &str, failed: &str) -> Self {
        let all_passed = !items.is_empty() && items.iter().all(|item| item.passed);
        Self {
            passed: all_passed,
            summary: if all_passed { passed } else { failed }.to_owned(),
            items,
            pictures: Vec::new(),
        }
    }

    fn failure(error: impl ToString) -> Self {
        Self {
            passed: false,
            summary: error.to_string(),
            items: Vec::new(),
            pictures: Vec::new(),
        }
    }
}

/// Why a check stopped early.
#[derive(Debug, thiserror::Error)]
enum CheckError {
    #[error(transparent)]
    Platform(#[from] PlatformError),
    #[error("Sky-Dev could not open a window it needs: {0}. Close some apps, then try again.")]
    Window(#[from] tauri::Error),
    #[error(transparent)]
    Microphone(#[from] sky_voice::VoiceError),
    #[error("{0}")]
    Stopped(&'static str),
}

async fn finish(
    app: &AppHandle,
    name: &'static str,
    check: impl Future<Output = Result<Report, CheckError>>,
) -> Report {
    let turn = app.state::<Turn>();
    let _turn = turn.0.lock().await;
    let report = check.await.unwrap_or_else(Report::failure);
    tracing::info!(
        name,
        passed = report.passed,
        summary = report.summary,
        "check finished"
    );
    report
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    permissions: Vec<PermissionStatus>,
    /// Titles of windows that only an administrator can control.
    blocked_windows: Vec<String>,
}

#[tauri::command]
pub async fn doctor_status(app: AppHandle) -> Status {
    let status = System::run(&app, |platform| {
        Ok(Status {
            permissions: platform.permissions.list(),
            blocked_windows: platform.accessibility.blocked_windows()?,
        })
    });
    status.await.unwrap_or_else(|error| {
        tracing::error!(%error, "could not read the permissions");
        Status {
            permissions: Vec::new(),
            blocked_windows: Vec::new(),
        }
    })
}

/// Returns a message for the user if it did not work.
#[tauri::command]
pub async fn request_permission(app: AppHandle, permission: Permission) -> Option<String> {
    System::run(&app, move |platform| {
        platform.permissions.request(permission)
    })
    .await
    .err()
    .map(|error| error.to_string())
}

#[tauri::command]
pub async fn check_capture(app: AppHandle) -> Report {
    finish(&app, "capture", capture::check(&app)).await
}

#[tauri::command]
pub async fn check_controls(app: AppHandle) -> Report {
    finish(&app, "controls", controls::check(&app)).await
}

/// Listens for a few seconds. Nothing is recorded or sent.
#[tauri::command]
pub async fn check_microphone(app: AppHandle) -> Report {
    finish(&app, "microphone", microphone::check(&app)).await
}

#[tauri::command]
pub async fn check_overlay(app: AppHandle) -> Report {
    finish(&app, "overlay", overlay::check(&app)).await
}

#[tauri::command]
pub async fn check_shortcut(app: AppHandle, shortcut: String) -> Report {
    // The talk key is ours already. It is let go while the check listens for
    // it, or the check would find it taken.
    voice::suspend_shortcut(&app);
    let report = finish(&app, "shortcut", shortcut::check(&app, &shortcut, None)).await;
    voice::resume_shortcut(&app);
    report
}

/// Says one sentence aloud. Nothing is sent anywhere.
#[tauri::command]
pub async fn check_speech(app: AppHandle) -> Report {
    finish(&app, "speech", speech::check(&app)).await
}

#[tauri::command]
pub async fn check_stop(app: AppHandle) -> Report {
    finish(&app, "stop", stop::check(&app)).await
}

#[cfg(test)]
mod tests {
    use super::{Item, Report};

    #[test]
    fn a_report_passes_only_if_every_item_does() {
        let good = || Item::new("a", true, "");
        let bad = || Item::new("b", false, "");
        assert!(Report::new(vec![good(), good()], "yes", "no").passed);
        assert!(!Report::new(vec![good(), bad()], "yes", "no").passed);
        // Finding nothing to test is not a success.
        let empty = Report::new(vec![], "yes", "no");
        assert!(!empty.passed);
        assert_eq!(empty.summary, "no");
    }
}
