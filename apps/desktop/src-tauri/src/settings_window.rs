//! The settings window. Closing it hides it; the app stays in the tray.

use tauri::{AppHandle, Manager, Window, WindowEvent};

use crate::{panel, platform::System};

const LABEL: &str = "settings";

pub fn show(app: &AppHandle) {
    panel::make_room(app);
    show_window(app, LABEL);
}

pub fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

/// Out of the way while Sky-Dev works.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(error) = window.hide()
    {
        tracing::error!(%error, "could not hide the settings");
    }
}

/// Shows a window and gives it the keyboard.
pub fn show_window(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        tracing::error!(label, "a window does not exist");
        return;
    };
    if let Err(error) = System::platform(app).apps.may_take_the_keyboard() {
        tracing::debug!(%error, "the system may keep the keyboard where it is");
    }
    let shown = panel::bring_back(app, &window)
        .and_then(|()| window.unminimize())
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::error!(%error, "could not show a window");
    }
}

/// Shows a window without asking for the keyboard.
pub fn show_quietly(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        tracing::error!(label, "a window does not exist");
        return;
    };
    if let Err(error) = panel::bring_back(app, &window).and_then(|()| window.show()) {
        tracing::error!(%error, "could not show a window");
    }
}

/// Turns the close button of the settings and the panel into "hide".
pub fn hide_on_close(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && [LABEL, panel::LABEL].contains(&window.label())
    {
        api.prevent_close();
        if let Err(error) = window.hide() {
            tracing::error!(%error, "could not hide a window");
        }
        if window.label() == panel::LABEL {
            panel::hidden(window.app_handle());
        }
    }
}
