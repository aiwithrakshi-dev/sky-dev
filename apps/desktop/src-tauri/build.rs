/// Listing commands here makes each one need an explicit permission in
/// capabilities/. Without this, every window could call every command.
const COMMANDS: &[&str] = &[
    "agree",
    "allow_control",
    "answer",
    "app_info",
    "check_capture",
    "check_controls",
    "check_overlay",
    "check_role",
    "check_shortcut",
    "check_stop",
    "continue_task",
    "doctor_status",
    "fit_panel",
    "hide_panel",
    "list_models",
    "models_status",
    "open_key_page",
    "open_panel",
    "open_settings",
    "overlay_painted",
    "panel_status",
    "paste_key",
    "pause_task",
    "preferences",
    "remove_key",
    "request_permission",
    "set_caution",
    "set_role",
    "set_server_address",
    "start_task",
    "stop_task",
    "tell_task",
    "test_connection",
    "test_page_changed",
    "usage",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )?;
    Ok(())
}
