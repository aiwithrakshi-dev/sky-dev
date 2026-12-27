//! Commands the webview may call. Each one also needs a permission in
//! `capabilities/` and an entry in `build.rs`.

use serde::Serialize;
use tauri::AppHandle;

use crate::{panel, settings_window};

#[derive(Debug, Serialize)]
pub struct AppInfo {
    name: String,
    version: String,
    os: &'static str,
    arch: &'static str,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    let package = app.package_info();
    AppInfo {
        name: package.name.clone(),
        version: package.version.to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    }
}

#[tauri::command]
pub async fn open_panel(app: AppHandle) {
    panel::show(&app);
}

#[tauri::command]
pub async fn open_settings(app: AppHandle) {
    settings_window::show(&app);
}
