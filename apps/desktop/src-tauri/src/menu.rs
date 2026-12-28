//! The menu of the icon next to the clock, in a small window of its own: how Sky-Dev
//! works, what it may see, and what today has cost. A Mac has menus like this one built
//! in, so there it is a menu of the system, see tray.rs.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sky_platform::Rect;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, Window, WindowEvent};

use crate::{
    agent::{self, view},
    history::{self, Today},
    keyboard,
    models::{Models, ModelsError, Result, blocking},
    overlay,
    places::Room,
    preferences::{self, ModeName, Preferences},
    settings_window,
    tray::TrayCommand,
    update, voice, windows,
};

pub const LABEL: &str = "menu";
const TITLE: &str = "Sky-Dev Menu";
/// It has just been opened, and may have to show something else than the last time.
const OPENED_EVENT: &str = "menu-opened";
/// The page draws for exactly this width.
const WIDTH: f64 = 336.0;
/// Until the page has told how high it is.
const USUAL_HEIGHT: f64 = 540.0;
const LOWEST: f64 = 80.0;
/// Between the menu and the edges of the display.
const EDGE: f64 = 8.0;

/// Where it was opened, in pixels, and how high the page wants it.
#[derive(Debug, Default)]
pub struct Opened(std::sync::Mutex<Place>);

#[derive(Debug, Clone, Copy)]
struct Place {
    click: PhysicalPosition<f64>,
    height: f64,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            click: PhysicalPosition::default(),
            height: USUAL_HEIGHT,
        }
    }
}

/// Makes the menu, hidden until somebody wants it.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    overlay::drawn_on(app, LABEL.to_owned(), TITLE)?
        .inner_size(WIDTH, USUAL_HEIGHT)
        // It goes when the user clicks elsewhere, and keys work in it as in every menu.
        .focusable(true)
        .visible(false)
        .build()?;
    Ok(())
}

/// There is no such window, so the icon has a menu of the system.
static FAILED: AtomicBool = AtomicBool::new(false);

pub fn has_failed() {
    FAILED.store(true, Ordering::Relaxed);
}

/// Whether the menu is a window of our own, or will be in a moment.
pub fn is_our_own() -> bool {
    cfg!(windows) && !FAILED.load(Ordering::Relaxed)
}

/// Opens it at the icon.
pub fn open(app: &AppHandle, click: PhysicalPosition<f64>) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let place = {
        let mut place = lock(app);
        place.click = click;
        *place
    };
    if let Err(error) = app.emit_to(LABEL, OPENED_EVENT, ()) {
        tracing::warn!(%error, "the menu may show what was true before");
    }
    if let Err(error) = put(&window, place) {
        tracing::warn!(%error, "could not move the menu");
    }
    settings_window::show_window(app, LABEL);
}

fn lock(app: &AppHandle) -> std::sync::MutexGuard<'_, Place> {
    app.state::<Opened>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn put(window: &WebviewWindow, place: Place) -> tauri::Result<()> {
    let rooms = windows::rooms(window)?;
    let at = (place.click.x, place.click.y);
    let there = rooms
        .iter()
        .copied()
        // The icon is in the taskbar, which belongs to none of them.
        .min_by(|one, other| off(one.area, at).total_cmp(&off(other.area, at)))
        .map(|room| beside(room, at, place.height));
    there.map_or(Ok(()), |there| windows::put(window, there))
}

/// How far a point is outside of a place.
fn off(area: Rect, (x, y): (f64, f64)) -> f64 {
    let off = |at: f64, start: f64, length: f64| (start - at).max(at - start - length).max(0.0);
    off(x, area.x, area.width).hypot(off(y, area.y, area.height))
}

/// As close to the icon as it fits, and never over the taskbar.
fn beside(Room { area, unit }: Room, (x, y): (f64, f64), height: f64) -> Rect {
    let edge = EDGE * unit;
    let width = WIDTH * unit;
    let height = (height * unit).min(area.height - 2.0 * edge);
    let within = |wanted: f64, start: f64, length: f64, own: f64| {
        wanted.min(start + length - edge - own).max(start + edge)
    };
    let is_below = y > area.y + area.height / 2.0;
    let top = if is_below { y - height } else { y };
    Rect::new(
        within(x - width / 2.0, area.x, area.width, width),
        within(top, area.y, area.height, height),
        width,
        height,
    )
}

/// A click elsewhere closes it, as every menu.
pub fn hide_when_left(window: &Window, event: &WindowEvent) {
    if window.label() == LABEL && matches!(event, WindowEvent::Focused(false)) {
        hide(window.app_handle());
    }
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && let Err(error) = window.hide()
    {
        tracing::warn!(%error, "could not close the menu");
    }
}

/// What the menu shows.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuStatus {
    /// What it is called: "Jarvis" for "Hey Jarvis".
    name: String,
    mode: ModeName,
    /// Without the permission, no mode does anything.
    allowed: bool,
    /// The keys that are held down to talk.
    shortcut: String,
    /// The app of the private mode, also while that is off.
    private_app: Option<String>,
    is_private: bool,
    /// The agent is open.
    awake: bool,
    /// A task runs, and whether it is paused.
    running: bool,
    paused: bool,
    /// There is something on the screen that can be cleared.
    marks: bool,
    today: Today,
    /// A newer version, if there is one.
    update: Option<String>,
}

#[tauri::command]
pub async fn menu_status(app: AppHandle) -> Result<MenuStatus> {
    let (paused, marks) = view::read(&app, |view| (view.is_paused(), view.has_marks()));
    let (name, shortcut) = (voice::short_name(&app), voice::shortcut(&app));
    let (running, (awake, _)) = (agent::is_running(&app), voice::is_seen(&app));
    let update = update::newer(&app);
    blocking(&app, move |models: &Models| {
        let preferences = Preferences::load(models)?;
        let choices = &preferences.choices;
        Ok(MenuStatus {
            name,
            mode: preferences.mode,
            allowed: preferences.allowed,
            shortcut,
            private_app: choices.last_only_app.as_ref().map(|app| app.name.clone()),
            is_private: choices.only_app.is_some(),
            awake,
            running,
            paused,
            marks,
            today: history::today(models)?,
            update,
        })
    })
    .await
}

/// Everything that can be chosen in it but the way of working, which leaves it open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Item {
    Open,
    Type,
    Pause,
    GoOn,
    Stop,
    Clear,
    Update,
    Settings,
    Sleep,
    Quit,
    /// Escape.
    Nothing,
}

#[tauri::command]
pub async fn choose_in_menu(app: AppHandle, item: Item) {
    hide(&app);
    let command = match item {
        Item::Open => TrayCommand::Wake,
        Item::Type => TrayCommand::Type,
        Item::Pause => TrayCommand::Pause,
        Item::GoOn => TrayCommand::GoOn,
        Item::Stop => TrayCommand::StopTask,
        Item::Clear => TrayCommand::ClearMarks,
        Item::Update => TrayCommand::Update,
        Item::Settings => TrayCommand::OpenSettings,
        Item::Sleep => TrayCommand::Sleep,
        Item::Quit => TrayCommand::Quit,
        Item::Nothing => {
            keyboard::leaves_the_taskbar(&app).await;
            return;
        }
    };
    command.run(&app);
}

/// The switch for the private mode. Without an app that it was for before, the settings
/// ask for one.
#[tauri::command]
pub async fn set_private(app: AppHandle, is_private: bool) -> Result<()> {
    if !preferences::set_private(&app, is_private).await? {
        hide(&app);
        settings_window::show_page(&app, Some("Privacy"));
    }
    Ok(())
}

/// The page tells how high it is.
#[tauri::command]
pub async fn fit_menu(app: AppHandle, height: f64) -> Result<()> {
    let place = {
        let mut place = lock(&app);
        place.height = height.max(LOWEST);
        *place
    };
    let Some(window) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    put(&window, place).map_err(|error| {
        tracing::warn!(%error, "could not move the menu");
        ModelsError::Interrupted
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_beside_the_icon_and_stays_on_the_display() {
        // The taskbar is at the bottom, 48 pixels high.
        let room = Room {
            area: Rect::new(0.0, 0.0, 1920.0, 1032.0),
            unit: 1.0,
        };
        for (name, click, height, there) in [
            (
                "at the bottom right",
                (1700.0, 1056.0),
                500.0,
                Rect::new(1532.0, 524.0, 336.0, 500.0),
            ),
            (
                "in the corner",
                (1910.0, 1056.0),
                500.0,
                Rect::new(1576.0, 524.0, 336.0, 500.0),
            ),
            (
                "taskbar at the top",
                (1700.0, -20.0),
                500.0,
                Rect::new(1532.0, 8.0, 336.0, 500.0),
            ),
            (
                "higher than the display",
                (1700.0, 1056.0),
                5000.0,
                Rect::new(1532.0, 8.0, 336.0, 1016.0),
            ),
        ] {
            assert_eq!(beside(room, click, height), there, "{name}");
        }
        // At 150 percent, a page counts in larger units.
        let large = Room { unit: 1.5, ..room };
        let there = beside(large, (1700.0, 1056.0), 400.0);
        assert_eq!((there.width, there.height), (504.0, 600.0));
        assert_eq!(there.x + there.width, 1908.0);
    }

    #[test]
    fn the_nearest_display_is_the_one_of_the_icon() {
        let (left, right) = (
            Rect::new(-1920.0, 0.0, 1920.0, 1032.0),
            Rect::new(0.0, 0.0, 1920.0, 1032.0),
        );
        let click = (1700.0, 1056.0);
        assert!(off(right, click) < off(left, click));
        assert!((off(right, click) - 24.0).abs() < 1e-9);
    }
}
