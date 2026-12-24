/// Listing commands here makes each one need an explicit permission in
/// capabilities/. Without this, every window could call every command.
const COMMANDS: &[&str] = &[
    "app_info",
    "check_capture",
    "check_controls",
    "check_overlay",
    "check_role",
    "check_shortcut",
    "doctor_status",
    "list_models",
    "models_status",
    "open_key_page",
    "overlay_painted",
    "paste_key",
    "remove_key",
    "request_permission",
    "set_role",
    "set_server_address",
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
