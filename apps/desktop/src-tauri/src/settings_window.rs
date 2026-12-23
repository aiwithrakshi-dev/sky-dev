//! The settings window. Closing it hides it; the app stays in the tray.

use tauri::{AppHandle, Manager, Window, WindowEvent};

const LABEL: &str = "settings";

/// Shows the settings window and gives it the keyboard.
pub fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        tracing::error!("the settings window does not exist");
        return;
    };
    let shown = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::error!(%error, "could not show the settings window");
    }
}

/// Turns the window's close button into "hide".
pub fn hide_on_close(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && window.label() == LABEL
    {
        api.prevent_close();
        if let Err(error) = window.hide() {
            tracing::error!(%error, "could not hide the settings window");
        }
    }
}
