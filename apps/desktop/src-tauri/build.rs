/// Listing commands here makes each one need an explicit permission in
/// capabilities/. Without this, every window could call every command.
const COMMANDS: &[&str] = &[
    "app_info",
    "check_capture",
    "check_controls",
    "check_overlay",
    "check_shortcut",
    "doctor_status",
    "overlay_painted",
    "request_permission",
    "test_page_changed",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )?;
    Ok(())
}
