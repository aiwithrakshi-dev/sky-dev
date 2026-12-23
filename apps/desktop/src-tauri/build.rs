fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Listing commands here makes each one need an explicit permission in
    // capabilities/. Without this, every window could call every command.
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["app_info"])),
    )?;
    Ok(())
}
