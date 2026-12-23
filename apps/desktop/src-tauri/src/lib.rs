//! The Sky-Dev desktop shell: tray icon, settings window and logging.

mod commands;
mod logging;
mod settings_window;
mod tray;

use tauri::{App, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// Starts the app and blocks until the user quits.
///
/// # Errors
///
/// Returns an error if the window or the web view cannot be created.
pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        // Must be the first plugin, so a second launch exits before it does
        // anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            settings_window::show(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            start(app);
            Ok(())
        })
        .on_window_event(settings_window::hide_on_close)
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .build(tauri::generate_context!())?;

    app.run(|_app, _event| {
        // Opening the app again from Finder brings the settings back.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            settings_window::show(_app);
        }
    });
    Ok(())
}

/// Tauri panics if `setup` returns an error, so failures are handled here.
fn start(app: &mut App) {
    // Sky-Dev is still usable without a log file.
    if let Err(error) = start_logging(app) {
        eprintln!("Sky-Dev is running without logs: {error}");
    }

    // Sky-Dev lives in the menu bar, so it has no Dock icon.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    // Without a tray icon there would be no way to reopen or quit the app.
    if let Err(error) = tray::create(app.handle()) {
        tracing::error!(%error, "could not create the tray icon");
        let handle = app.handle().clone();
        app.dialog()
            .message("Sky-Dev could not add its tray icon, so it has to close. Restart your computer, then open Sky-Dev again.")
            .title("Sky-Dev could not start")
            .kind(MessageDialogKind::Error)
            .show(move |_| handle.exit(1));
        return;
    }

    settings_window::show(app.handle());
    tracing::info!(
        version = %app.package_info().version,
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        "started"
    );
}

fn start_logging(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let guard = logging::init(&app.path().app_log_dir()?)?;
    app.manage(guard);
    Ok(())
}
