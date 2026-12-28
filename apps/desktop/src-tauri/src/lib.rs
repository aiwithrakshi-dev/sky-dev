//! The Sky-Dev desktop shell: tray icon, windows, logging and Doctor.

mod agent;
mod commands;
mod doctor;
mod history;
mod keyboard;
mod logging;
mod memory;
mod menu;
mod models;
mod orb;
mod overlay;
mod panel;
mod places;
mod platform;
mod preferences;
mod settings_window;
mod tray;
mod update;
mod voice;
mod windows;

use models::Models;
pub use models::{FORGET_KEYS, forget_keys};
use tauri::{App, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// Starts the app and blocks until the user quits.
///
/// # Errors
///
/// Returns an error if the window or the web view cannot be created.
pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        // Otherwise the window library asks Windows for raw input, and then our
        // own hooks hear nothing while one of our windows has the keyboard: Esc
        // twice would not stop a task.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // Must be the first plugin, so a second launch exits before it does
        // anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            panel::show_main(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(preferences::AT_LOGIN)
                .build(),
        )
        .manage(platform::System::start())
        .manage(doctor::Turn::default())
        .manage(doctor::TestPageState::default())
        .manage(overlay::Painted::default())
        .manage(agent::Current::default())
        .manage(agent::talk::Conversation::default())
        .manage(agent::marks::Marks::default())
        .manage(menu::Opened::default())
        .manage(orb::Orb::default())
        .manage(voice::Voice::default())
        .manage(update::Updates::default())
        .setup(|app| {
            start(app);
            Ok(())
        })
        .on_window_event(settings_window::hide_on_close)
        .on_window_event(keyboard::follow)
        .on_window_event(menu::hide_when_left)
        .invoke_handler(tauri::generate_handler![
            agent::commands::agree,
            agent::commands::answer,
            agent::commands::clear_marks,
            agent::commands::did_it,
            agent::commands::do_it_for_me,
            agent::commands::need_help,
            agent::commands::panel_status,
            agent::commands::pause_task,
            agent::commands::show_again,
            agent::commands::start_task,
            agent::commands::tell_task,
            commands::app_info,
            commands::open_panel,
            commands::open_settings,
            doctor::check_capture,
            doctor::check_controls,
            doctor::check_microphone,
            doctor::check_overlay,
            doctor::check_shortcut,
            doctor::check_speech,
            doctor::check_stop,
            doctor::doctor_status,
            doctor::request_permission,
            doctor::controls::test_page_changed,
            doctor::microphone::hear_level,
            doctor::microphone::microphones,
            history::export_history,
            history::export_usage,
            history::history,
            history::open_pictures,
            history::wipe_history,
            memory::forget_everything,
            memory::forget_lesson,
            memory::lessons,
            menu::choose_in_menu,
            menu::fit_menu,
            menu::menu_status,
            menu::set_private,
            voice::left_out::left_out_today,
            voice::owner::forget_my_voice,
            voice::owner::set_only_me,
            voice::owner::teach_voice,
            models::commands::check_role,
            models::commands::list_models,
            models::commands::models_status,
            models::commands::open_key_page,
            models::commands::paste_key,
            models::commands::remove_key,
            models::commands::set_role,
            models::commands::set_server_address,
            models::commands::test_connection,
            models::commands::usage,
            models::here::cancel_speech_download,
            models::here::download_speech_model,
            models::here::remove_speech_model,
            models::here::speech_here,
            models::here::test_speech_model,
            models::here::use_speech_model,
            orb::click_orb,
            orb::open_orb_menu,
            orb::orb_status,
            overlay::overlay_painted,
            panel::close_agent,
            panel::fit_panel,
            panel::leave_line,
            panel::touch_card,
            preferences::allow_control,
            preferences::allow_microphone,
            preferences::is_welcomed,
            preferences::open_apps,
            preferences::preferences,
            preferences::save_choices,
            preferences::set_asks,
            preferences::set_caution,
            preferences::set_mode,
            preferences::set_starts_at_login,
            preferences::set_welcomed,
            preferences::starts_at_login,
            update::check_for_update,
            update::install_update,
            update::put_off_update,
            update::update_status,
            voice::commands::forget_voice,
            voice::commands::hold_talk_shortcut,
            voice::commands::list_voices,
            voice::commands::listen,
            voice::commands::save_name,
            voice::commands::save_voice,
            voice::commands::set_ear,
            voice::commands::set_talk_shortcut,
            voice::commands::set_voice_options,
            voice::commands::try_name,
            voice::commands::voice_status,
        ])
        .build(tauri::generate_context!())?;

    app.run(|_app, _event| {
        // Opening the app again from Finder brings it back.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            panel::show_main(_app);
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

    match Models::open(app.handle()) {
        Ok(models) => {
            app.manage(models);
            preferences::apply(app.handle());
        }
        Err(error) => {
            tracing::error!(%error, "could not open the user's data");
            stop_with_message(app, &format!("Sky-Dev could not open its data. {error}"));
            return;
        }
    }

    // The agent belongs to its card, so that comes first.
    if let Err(error) = panel::create(app.handle()).and_then(|()| orb::create(app.handle())) {
        tracing::error!(%error, "could not create the agent");
        stop_with_message(
            app,
            "Sky-Dev could not open its windows. Restart your computer, then open Sky-Dev again.",
        );
        return;
    }

    let platform = platform::System::platform(app.handle());
    if let Err(error) = platform.apps.stay_when_hidden() {
        tracing::warn!(%error, "hiding the settings may hide the agent as well");
    }

    // Without this window, the icon has a menu of the system.
    if cfg!(windows)
        && let Err(error) = menu::create(app.handle())
    {
        tracing::warn!(%error, "could not create the menu of the tray icon");
    }

    // Without a tray icon there would be no way to reopen or quit the app.
    if let Err(error) = tray::create(app.handle()) {
        tracing::error!(%error, "could not create the tray icon");
        stop_with_message(
            app,
            "Sky-Dev could not add its tray icon, so it has to close. Restart your computer, then open Sky-Dev again.",
        );
        return;
    }

    tracing::info!(
        version = %app.package_info().version,
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        "started"
    );
    match doctor::self_test_requested(std::env::args_os()) {
        Some(report) => {
            tauri::async_runtime::spawn(doctor::run_self_test(app.handle().clone(), report));
        }
        None => {
            // Before the agent shows, so that it knows how the user wants to talk.
            voice::start(app.handle());
            voice::watch(app.handle());
            orb::settle(app.handle());
            // Whoever has just signed in has not asked for anything yet. Whoever
            // has just updated waits for the app to come back.
            let at_login = std::env::args().any(|argument| argument == preferences::AT_LOGIN);
            if update::has_just_updated(app.handle()) || !at_login {
                panel::show_main(app.handle());
            }
            update::watch(app.handle());
        }
    }
}

/// Shows why the app cannot run, then quits.
fn stop_with_message(app: &App, message: &str) {
    let handle = app.handle().clone();
    app.dialog()
        .message(message)
        .title("Sky-Dev could not start")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

fn start_logging(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let guard = logging::init(&app.path().app_log_dir()?)?;
    app.manage(guard);
    Ok(())
}
