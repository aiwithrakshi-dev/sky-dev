//! Runs every check without a user: `sky-dev --self-test report.json`.
//!
//! For the last one, something else has to press Esc twice. The file
//! `report.json.waiting` appears when it is time.

use std::{ffi::OsString, path::PathBuf};

use sky_platform::parse_keys;
use tauri::AppHandle;

use super::{Report, capture, controls, finish, overlay, shortcut, stop};
use crate::settings_window;

/// Not used by common apps, so nothing else reacts to it.
const SHORTCUT: &str = "Ctrl+Shift+F9";

/// Where to write the report, if the app was started for a self-test.
pub fn requested(mut arguments: impl Iterator<Item = OsString>) -> Option<PathBuf> {
    arguments
        .find(|argument| argument == "--self-test")
        .and_then(|_| arguments.next())
        .map(PathBuf::from)
}

/// Writes the report, then quits. The exit code is 0 only if all checks pass.
pub async fn run(app: AppHandle, path: PathBuf) {
    let keys = parse_keys(SHORTCUT).ok();
    let checks: [(&str, Report); 5] = [
        (
            "capture",
            finish(&app, "capture", capture::check(&app)).await,
        ),
        (
            "controls",
            finish(&app, "controls", controls::check(&app)).await,
        ),
        (
            "overlay",
            finish(&app, "overlay", overlay::check(&app)).await,
        ),
        (
            "shortcut",
            finish(&app, "shortcut", shortcut::check(&app, SHORTCUT, keys)).await,
        ),
        ("stop", {
            // Our own window in front is the harder case.
            settings_window::show(&app);
            let mut waiting = path.clone().into_os_string();
            waiting.push(".waiting");
            if let Err(error) = std::fs::write(waiting, "") {
                tracing::error!(%error, "could not ask for the Esc key");
            }
            finish(&app, "stop", stop::check(&app)).await
        }),
    ];
    let passed = checks.iter().all(|(_, report)| report.passed);
    // Pictures of the screen do not belong in a file.
    let report: serde_json::Map<_, _> = checks
        .into_iter()
        .map(|(name, mut report)| {
            report.pictures.clear();
            (name.to_owned(), serde_json::json!(report))
        })
        .collect();

    let text = format!("{:#}\n", serde_json::Value::Object(report));
    if let Err(error) = std::fs::write(&path, text) {
        tracing::error!(%error, "could not write the self-test report");
        app.exit(2);
        return;
    }
    app.exit(i32::from(!passed));
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::requested;

    #[test]
    fn the_report_path_is_read_from_the_command_line() {
        let read = |arguments: &[&str]| requested(arguments.iter().map(Into::into));
        assert_eq!(read(&["sky-dev"]), None);
        assert_eq!(read(&["sky-dev", "--self-test"]), None);
        assert_eq!(
            read(&["sky-dev", "--self-test", "out.json"]),
            Some(PathBuf::from("out.json"))
        );
    }
}
