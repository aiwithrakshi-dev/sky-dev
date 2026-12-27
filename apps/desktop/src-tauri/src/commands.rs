//! Commands the webview may call. Each one also needs a permission in
//! `capabilities/` and an entry in `build.rs`.

use serde::Serialize;
use tauri::AppHandle;

use crate::{
    settings_window,
    voice::{self, Woken},
};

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

/// Opens the agent, from the settings.
#[tauri::command]
pub async fn open_panel(app: AppHandle) {
    voice::wake(&app, Woken::ByHand);
}

/// `page` is the name of one of their pages. Without it, they open where they were.
#[tauri::command]
pub async fn open_settings(app: AppHandle, page: Option<String>) {
    settings_window::show_page(&app, page.as_deref());
}
