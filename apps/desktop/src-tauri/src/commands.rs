//! Commands the webview may call. Each one also needs a permission in
//! `capabilities/` and an entry in `build.rs`.

use serde::Serialize;
use tauri::AppHandle;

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
