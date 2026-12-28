//! The settings window. Closing it hides it; the app stays in the tray.

use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use sky_platform::Rect;
use tauri::{
    AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent,
    webview::{PageLoadEvent, PageLoadPayload},
};
use tokio::{
    sync::mpsc,
    time::{sleep, timeout},
};

use crate::{menu, orb, panel, places::brought_back, platform::System, startup, voice, windows};

pub const LABEL: &str = "settings";
const PAGE_EVENT: &str = "settings-page";
const TIME_TO_LOAD: Duration = Duration::from_secs(10);
/// The page listens a moment after it was loaded.
const TO_BEGIN: Duration = Duration::from_millis(300);

/// The displays as they were when the settings were put away.
static DISPLAYS_THEN: Mutex<Option<Vec<Rect>>> = Mutex::new(None);
/// How often the user has asked for the settings.
static ASKED_FOR: AtomicU32 = AtomicU32::new(0);

/// Creates the window if there is none, and waits until its page can hear what it is told.
pub async fn be_there(app: &AppHandle) {
    static MAKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = MAKING.lock().await;
    if app.get_webview_window(LABEL).is_some() {
        return;
    }
    let config = app.config().app.windows.iter().find(|it| it.label == LABEL);
    let Some(config) = config else {
        tracing::error!("nobody has described the settings");
        return;
    };
    let (loaded, mut has_loaded) = mpsc::unbounded_channel();
    let made = WebviewWindowBuilder::from_config(app, config).and_then(|window| {
        let tells = move |_, payload: PageLoadPayload<'_>| {
            if payload.event() == PageLoadEvent::Finished {
                // Nobody may be waiting for it any more.
                let _ = loaded.send(());
            }
        };
        window.on_page_load(tells).build()
    });
    if let Err(error) = made {
        tracing::error!(%error, "could not create the settings");
        return;
    }
    if timeout(TIME_TO_LOAD, has_loaded.recv()).await.is_ok() {
        sleep(TO_BEGIN).await;
    }
}

pub fn show(app: &AppHandle) {
    show_page(app, None);
}

/// Opens the settings at one of their pages, or where they were.
pub fn show_page(app: &AppHandle, page: Option<&str>) {
    ASKED_FOR.fetch_add(1, Ordering::Relaxed);
    panel::make_room(app);
    if !startup::is_ready_to_open() {
        return;
    }
    let Some(window) = app.get_webview_window(LABEL) else {
        // Nobody has needed it yet.
        let (app, page) = (app.clone(), page.map(str::to_owned));
        tauri::async_runtime::spawn(async move {
            be_there(&app).await;
            if app.get_webview_window(LABEL).is_some() {
                show_page(&app, page.as_deref());
            }
        });
        return;
    };
    if let Err(error) = bring_back(&window) {
        tracing::warn!(%error, "the settings may be out of sight");
    }
    if let Some(page) = page
        && let Err(error) = app.emit_to(LABEL, PAGE_EVENT, page)
    {
        tracing::warn!(%error, "could not open a page of the settings");
    }
    show_window(app, LABEL);
}

/// How often the user has wanted to see them.
pub fn times_asked() -> u32 {
    ASKED_FOR.load(Ordering::Relaxed)
}

pub fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

/// Out of the way while Sky-Dev works.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(error) = put_away(&window)
    {
        tracing::error!(%error, "could not hide the settings");
    }
}

fn put_away(window: &WebviewWindow) -> tauri::Result<()> {
    // If they were hidden before, the displays may have changed since.
    if window.is_visible()? {
        // This asks the main thread, which may want the same lock at that moment.
        let now = displays(window)?;
        let mut then = DISPLAYS_THEN.lock().unwrap_or_else(PoisonError::into_inner);
        *then = Some(now);
    }
    window.hide()
}

/// The display that they were on may have been unplugged since, or be a smaller one,
/// and Windows only moves the windows that can be seen.
fn bring_back(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible()? {
        return Ok(());
    }
    let (place, displays) = (windows::area(window)?, displays(window)?);
    // If they were never put away, they are where Sky-Dev has made them.
    let have_changed = DISPLAYS_THEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_none_or(|then| *then != displays);
    let Some(there) = brought_back(place, &displays, have_changed) else {
        return Ok(());
    };
    tracing::info!("the settings were on a display that is gone, or has changed");
    windows::move_to(window, (there.x, there.y))
}

fn displays(window: &WebviewWindow) -> tauri::Result<Vec<Rect>> {
    let rooms = windows::rooms(window)?;
    Ok(rooms.into_iter().map(|room| room.area).collect())
}

/// Shows a window and gives it the keyboard.
pub fn show_window(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        tracing::error!(label, "a window does not exist");
        return;
    };
    ask_for_the_keyboard(app);
    let shown = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::error!(%error, "could not show a window");
    }
}

/// Whether the user is typing in the settings, or could be. Call it while the
/// card is put away. The window library cannot tell on Windows: there the page in
/// the window has the keyboard, and not the window itself.
pub async fn has_the_keyboard(app: &AppHandle) -> bool {
    let ours = System::run(app, |platform| platform.apps.ours_in_front());
    is_open(app) && ours.await.unwrap_or(false)
}

/// Gives the settings or the card the keyboard again, because the user was there before.
pub fn take_the_keyboard(app: &AppHandle, label: &str) {
    ask_for_the_keyboard(app);
    if let Some(window) = app.get_webview_window(label)
        && let Err(error) = window.set_focus()
    {
        tracing::warn!(%error, label, "a window has lost the keyboard");
    }
}

fn ask_for_the_keyboard(app: &AppHandle) {
    if let Err(error) = System::platform(app).apps.may_take_the_keyboard() {
        tracing::debug!(%error, "the system may keep the keyboard where it is");
    }
}

/// Shows a window and leaves the keyboard where it is. Returns before it is
/// there.
pub fn show_quietly(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        tracing::error!(label, "a window does not exist");
        return;
    };
    // The agent never has the keyboard.
    let can_have_it = label != orb::LABEL;
    let platform = System::platform(app);
    let shown = window.clone().run_on_main_thread(move || {
        platform.apps.without_the_keyboard(&mut || {
            // Windows leaves the keyboard alone if a window cannot have it. If
            // that is only refused, there may be nobody who has it afterwards.
            let shown = window.set_focusable(false).and_then(|()| window.show());
            let shown = shown.and_then(|()| {
                if can_have_it {
                    window.set_focusable(true)
                } else {
                    Ok(())
                }
            });
            if let Err(error) = shown {
                tracing::error!(%error, "could not show a window");
            }
        });
    });
    if let Err(error) = shown {
        tracing::error!(%error, "could not show a window");
    }
}

/// Turns the system's own ways to close a window into putting it away.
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
        orb::LABEL | panel::LABEL => {
            api.prevent_close();
            voice::go_to_sleep(app);
        }
        menu::LABEL => {
            api.prevent_close();
            menu::hide(app);
        }
        _ => {}
    }
}
