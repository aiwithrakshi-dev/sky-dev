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

/// Whether the user is typing in the settings, or could be. Call it while the
/// bar is put away. The window library cannot tell on Windows: there the page in
/// the window has the keyboard, and not the window itself.
pub async fn has_the_keyboard(app: &AppHandle) -> bool {
    let ours = System::run(app, |platform| platform.apps.ours_in_front());
    is_open(app) && ours.await.unwrap_or(false)
}

/// Gives the settings the keyboard, because the user was there before they used
/// the bar.
pub fn take_the_keyboard(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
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
            // Windows leaves the keyboard alone if a window cannot have it. If
            // that is only refused, there may be nobody who has it afterwards.
            let shown = window.set_focusable(false).and_then(|()| window.show());
            if let Err(error) = shown.and_then(|()| window.set_focusable(true)) {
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
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle();
    match window.label() {
        LABEL => {
            api.prevent_close();
            hide(app);
        }
        panel::LABEL => {
            api.prevent_close();
            panel::close(app);
        }
        _ => {}
    }
}
