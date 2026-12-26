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
        && let Err(error) = panel::put_away(&window)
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

/// Whether the user is typing in the settings, or could be.
pub fn has_the_keyboard(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL)
        .is_some_and(|window| window.is_focused().unwrap_or(false))
}

/// Another window of ours has been shown. A Mac gives that one the keyboard.
pub fn keep_the_keyboard(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && !has_the_keyboard(app)
        && let Err(error) = window.set_focus()
    {
        tracing::warn!(%error, "the settings have lost the keyboard");
    }
}

/// Shows a window and leaves the keyboard where it is. Returns before it is
/// there.
pub fn show_quietly(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        tracing::error!(label, "a window does not exist");
        return;
    };
    if let Err(error) = panel::bring_back(app, &window) {
        tracing::warn!(%error, "a window may be out of sight");
    }
    let platform = System::platform(app);
    let shown = window.clone().run_on_main_thread(move || {
        platform.apps.without_the_keyboard(&mut || {
            if let Err(error) = window.show() {
                tracing::error!(%error, "could not show a window");
            }
        });
    });
    if let Err(error) = shown {
        tracing::error!(%error, "could not show a window");
    }
}

/// Turns the close button of the settings and the panel into "hide".
pub fn hide_on_close(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && [LABEL, panel::LABEL].contains(&window.label())
    {
        api.prevent_close();
        let page = window.app_handle().get_webview_window(window.label());
        if let Some(Err(error)) = page.map(|window| panel::put_away(&window)) {
            tracing::error!(%error, "could not hide a window");
        }
        if window.label() == panel::LABEL {
            panel::hidden(window.app_handle());
        }
    }
}
