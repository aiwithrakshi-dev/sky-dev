/// Listing commands here makes each one need an explicit permission in
/// capabilities/. Without this, every window could call every command.
const COMMANDS: &[&str] = &[
    "agree",
    "allow_control",
    "allow_microphone",
    "answer",
    "app_info",
    "check_capture",
    "check_controls",
    "check_microphone",
    "check_overlay",
    "check_role",
    "check_shortcut",
    "check_speech",
    "check_stop",
    "continue_task",
    "doctor_status",
    "fit_panel",
    "hide_panel",
    "hold_talk_shortcut",
    "list_models",
    "listen",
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
    "set_mode",
    "set_role",
    "set_server_address",
    "set_talk_shortcut",
    "set_voice_options",
    "start_task",
    "stop_listening",
    "stop_speaking",
    "stop_task",
    "tell_task",
    "test_connection",
    "test_page_changed",
    "usage",
    "voice_status",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )?;
    Ok(())
}
