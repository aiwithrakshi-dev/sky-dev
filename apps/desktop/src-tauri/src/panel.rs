//! The pill where the user gives tasks: type, play, pause and stop. It stays
//! above other windows and is left out of what the agent sees.

use std::{
    collections::HashMap,
    sync::{
        LazyLock, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use sky_platform::{PANEL_TITLE, Point, Rect};
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tokio::{
    sync::Mutex,
    time::{sleep, timeout},
};

use crate::{
    agent::{self, give_keyboard_back, marks, view},
    bar_place::{Bar, Pill, brought_back},
    platform::System,
    settings_window, voice,
};

pub const LABEL: &str = "panel";
/// The pill and room for its shadow.
const WIDTH: f64 = 644.0;
/// One line, and the distance to the end of the display. The page asks for
/// more when it has more to show.
const PILL: Pill = Pill {
    height: 84.0,
    margin: 24.0,
};
const HIGHEST: f64 = 600.0;

/// How long a system may take to give the bar the keyboard that did not ask for
/// it. Windows was seen not to do that at all.
const TIME_TO_GET_IT: Duration =
    Duration::from_millis(if cfg!(target_os = "macos") { 300 } else { 0 });
const LOOK_AGAIN: Duration = Duration::from_millis(20);
/// How long the bar stays at most after the user has put it away, while the
/// keyboard goes to someone else.
const TIME_TO_LEAVE: Duration = Duration::from_millis(300);

/// The bar is near the bottom of its display, so its cards are above the pill.
static IS_LOW: AtomicBool = AtomicBool::new(false);
/// How often the user has asked for the bar, and for the keyboard in it.
static ASKED_FOR: AtomicU32 = AtomicU32::new(0);
/// Held while the bar is moved. Where it goes depends on where it is.
static MOVING: Mutex<()> = Mutex::const_new(());
/// The displays as they were when each window was put away, by its label.
static ROOMS_THEN: LazyLock<std::sync::Mutex<HashMap<String, Vec<Rect>>>> =
    LazyLock::new(std::sync::Mutex::default);

/// Makes the bar, hidden until it is needed.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title(PANEL_TITLE)
        .inner_size(WIDTH, PILL.height)
        // The page draws a rounded pill, and nothing around it.
        .transparent(true)
        // Without this, some versions of Windows paint it white.
        .no_redirection_bitmap(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        // "Show desktop" puts every window away that can be. Stop stays.
        .minimizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .content_protected(true)
        // A Mac uses up the first click on a window that is not in front, so
        // Stop would take two.
        .accept_first_mouse(true)
        .visible(false)
        .build()?;
    if let Some(monitor) = window.primary_monitor()? {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let corner = area.position.to_logical::<f64>(scale);
        let size = area.size.to_logical::<f64>(scale);
        window.set_position(LogicalPosition::new(
            corner.x + (size.width - WIDTH) / 2.0,
            corner.y + PILL.margin,
        ))?;
    }
    remember_rooms(&window);
    Ok(())
}

pub fn show(app: &AppHandle) {
    ASKED_FOR.fetch_add(1, Ordering::Relaxed);
    settings_window::show_window(app, LABEL);
    has_appeared(app);
}

/// Tells everyone else that the bar is there.
fn has_appeared(app: &AppHandle) {
    voice::pill_opened(app);
    has_changed(app);
}

/// The parts of the displays that windows can use, in screen units, the main one
/// first.
fn rooms(window: &WebviewWindow) -> tauri::Result<Vec<Rect>> {
    let main = window.primary_monitor()?.map(|monitor| *monitor.position());
    let mut monitors = window.available_monitors()?;
    monitors.sort_by_key(|monitor| Some(*monitor.position()) != main);
    let room = |monitor: &Monitor| {
        // A Mac counts in points, and every display has its own.
        let unit = if cfg!(target_os = "macos") {
            monitor.scale_factor()
        } else {
            1.0
        };
        let room = monitor.work_area();
        Rect::new(
            f64::from(room.position.x) / unit,
            f64::from(room.position.y) / unit,
            f64::from(room.size.width) / unit,
            f64::from(room.size.height) / unit,
        )
    };
    Ok(monitors.iter().map(room).collect())
}

/// Hides a window that comes back in the same place.
pub fn put_away(window: &WebviewWindow) -> tauri::Result<()> {
    // For one that was hidden before, the displays may have changed since.
    if window.is_visible()? {
        remember_rooms(window);
    }
    window.hide()
}

fn remember_rooms(window: &WebviewWindow) {
    match rooms(window) {
        Ok(rooms) => {
            let mut then = ROOMS_THEN.lock().unwrap_or_else(PoisonError::into_inner);
            then.insert(window.label().to_owned(), rooms);
        }
        Err(error) => tracing::warn!(%error, "could not tell where the displays are"),
    }
}

/// Call before a window is shown. The display that it was on may have been
/// unplugged since, or be a smaller one, and Windows only moves the windows that
/// can be seen.
pub fn bring_back(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible()? {
        return Ok(());
    }
    let is_bar = window.label() == LABEL;
    let (place, rooms) = (area(window)?, rooms(window)?);
    // A window that was never put away is where Sky-Dev has made it.
    let have_changed = ROOMS_THEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(window.label())
        .is_none_or(|then| *then != rooms);
    let top = is_bar.then_some(PILL.margin);
    let Some(there) = brought_back(place, &rooms, top, have_changed) else {
        return Ok(());
    };
    tracing::info!("a window was on a display that is gone, or has changed");
    if is_bar {
        // Whether it is near the bottom shows when the page asks for room.
        IS_LOW.store(false, Ordering::Relaxed);
        view::set_below(app, false);
    }
    if cfg!(target_os = "macos") {
        window.set_position(LogicalPosition::new(there.x, there.y))
    } else {
        window.set_position(PhysicalPosition::new(there.x, there.y))
    }
}

/// Shows the bar to someone who talks to it. If it is there already, the
/// keyboard stays where it is: taking it would close the menu that they are
/// talking about. Otherwise it opens where it does not cover what they point
/// at.
pub fn show_for_talking(app: &AppHandle) {
    if place(app).is_some() {
        voice::pill_opened(app);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Ok(Point { x, y }) = System::run(&app, |platform| platform.input.pointer()).await {
            stay_clear_of(&app, &[Rect::new(x, y, 1.0, 1.0)]).await;
        }
        show_beside(&app).await;
    });
}

/// Shows the bar to someone who may be typing in their app, or have a menu open
/// there. It does not ask for the keyboard.
pub async fn show_beside(app: &AppHandle) {
    if place(app).is_some() {
        return;
    }
    let asked = ASKED_FOR.load(Ordering::Relaxed);
    let in_settings = settings_window::has_the_keyboard(app).await;
    settings_window::show_quietly(app, LABEL);
    has_appeared(app);
    // The answer to this comes once the bar is there.
    let _ = place(app);
    // They are ours as well, so the keyboard is not given to anyone else. What the
    // user is typing there does not belong into the bar.
    if in_settings {
        settings_window::take_the_keyboard(app);
        return;
    }
    // It should not have the keyboard now, and somebody else should. Nobody knows
    // that of every system, and a Mac takes its time.
    let start = Instant::now();
    loop {
        // By now the user may have asked for it.
        let is_wanted = ASKED_FOR.load(Ordering::Relaxed) != asked;
        if is_wanted || give_keyboard_back(app).await || start.elapsed() >= TIME_TO_GET_IT {
            return;
        }
        sleep(LOOK_AGAIN).await;
    }
}

/// What opening the app shows: the bar, or the settings while something is
/// still missing for the first task.
pub fn show_main(app: &AppHandle) {
    if agent::is_set_up(app) {
        show(app);
    } else {
        settings_window::show(app);
    }
}

/// Where a window is, in screen units.
pub fn area(window: &WebviewWindow) -> tauri::Result<Rect> {
    let (corner, size) = (window.outer_position()?, window.outer_size()?);
    // Tauri counts in pixels. So does Windows, but macOS counts in points.
    let unit = if cfg!(target_os = "macos") {
        window.scale_factor()?
    } else {
        1.0
    };
    Ok(Rect::new(
        f64::from(corner.x) / unit,
        f64::from(corner.y) / unit,
        f64::from(size.width) / unit,
        f64::from(size.height) / unit,
    ))
}

/// Where the bar is, in screen units. `None` while it is put away.
pub fn place(app: &AppHandle) -> Option<Rect> {
    let window = app.get_webview_window(LABEL)?;
    window
        .is_visible()
        .unwrap_or(false)
        .then(|| area(&window).ok())?
}

/// Whether the bar can be seen near the bottom of its display.
pub fn is_low(app: &AppHandle) -> bool {
    place(app).is_some() && matches!(Stand::of(app), Ok(Some(stand)) if stand.settled().is_low)
}

/// The bar on its display, both in the units of its page.
struct Stand {
    window: WebviewWindow,
    bar: Bar,
    display: Rect,
    /// How many units of the page one unit of the screen is.
    units: f64,
}

impl Stand {
    fn of(app: &AppHandle) -> tauri::Result<Option<Self>> {
        let Some(window) = app.get_webview_window(LABEL) else {
            return Ok(None);
        };
        let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) else {
            return Ok(None);
        };
        let scale = System::page_scale(window.scale_factor()?);
        let units = if cfg!(target_os = "macos") {
            1.0
        } else {
            1.0 / scale
        };
        let room = monitor.work_area();
        let corner = room.position.to_logical::<f64>(scale);
        let size = room.size.to_logical::<f64>(scale);
        Ok(Some(Self {
            bar: Bar {
                area: scaled(area(&window)?, units),
                is_low: IS_LOW.load(Ordering::Relaxed),
            },
            display: Rect::new(corner.x, corner.y, size.width, size.height),
            units,
            window,
        }))
    }

    /// The bar as it stands. The user may have dragged it to the other end.
    fn settled(&self) -> Bar {
        let Rect { width, height, .. } = self.bar.area;
        self.bar.with_size(width, height, PILL, self.display)
    }

    fn move_to(&self, app: &AppHandle, bar: Bar) -> tauri::Result<()> {
        IS_LOW.store(bar.is_low, Ordering::Relaxed);
        view::set_below(app, bar.is_low);
        let (old, new) = (self.bar.area, bar.area);
        // Less than a pixel is only a matter of rounding.
        let differs = |old: f64, new: f64| (new - old).abs() >= 1.0;
        let is_resized = differs(old.width, new.width) || differs(old.height, new.height);
        // A bar that only grows downwards stays put, also in the middle of
        // being dragged. A Mac keeps the lower edge where it is instead.
        let is_moved = differs(old.x, new.x)
            || differs(old.y, new.y)
            || cfg!(target_os = "macos") && is_resized;
        if cfg!(target_os = "macos") {
            // At once, so that nobody sees the pill anywhere in between.
            let window = self.window.clone();
            return self.window.run_on_main_thread(move || {
                let size = LogicalSize::new(new.width, new.height);
                let corner = LogicalPosition::new(new.x, new.y);
                let resized = if is_resized {
                    window.set_size(size)
                } else {
                    Ok(())
                };
                let moved = resized.and_then(|()| {
                    if is_moved {
                        window.set_position(corner)
                    } else {
                        Ok(())
                    }
                });
                if let Err(error) = moved {
                    tracing::warn!(%error, "could not move the bar");
                }
            });
        }
        let Rect {
            x,
            y,
            width,
            height,
        } = scaled(new, 1.0 / self.units);
        // The end where the pill is stays where it is, to the pixel. Otherwise a
        // low bar would creep down each time it opens.
        let rounded = height.round();
        let y = if bar.is_low {
            (y + height).round() - rounded
        } else {
            y
        };
        let height = rounded;
        if is_resized {
            self.window.set_size(PhysicalSize::new(width, height))?;
        }
        if is_moved {
            self.window.set_position(PhysicalPosition::new(x, y))?;
        }
        Ok(())
    }
}

fn scaled(rect: Rect, by: f64) -> Rect {
    Rect::new(rect.x * by, rect.y * by, rect.width * by, rect.height * by)
}

/// The page tells how much room it needs.
#[tauri::command]
pub async fn fit_panel(app: AppHandle, height: f64) {
    let _turn = MOVING.lock().await;
    let height = height.clamp(PILL.height, HIGHEST);
    let fitted = Stand::of(&app).and_then(|stand| match stand {
        Some(stand) => stand.move_to(
            &app,
            stand.bar.with_size(WIDTH, height, PILL, stand.display),
        ),
        None => Ok(()),
    });
    if let Err(error) = fitted {
        tracing::error!(%error, "could not fit the panel");
    }
}

/// Goes to the other end of the display if the bar covers what the user has to
/// see, which is in screen units. The last of it is what they are to use. Stays
/// while the pointer is on it: then it is about to be used. Returns whether it
/// has moved.
pub async fn make_way(app: &AppHandle, seen: &[Rect]) -> bool {
    let Some(bar) = place(app) else {
        return false;
    };
    let pointer = System::run(app, |platform| platform.input.pointer()).await;
    if pointer.is_ok_and(|pointer| bar.contains(pointer)) {
        return false;
    }
    stay_clear_of(app, seen).await
}

/// The same, whether the bar can be seen or not, and wherever the pointer is.
async fn stay_clear_of(app: &AppHandle, seen: &[Rect]) -> bool {
    let _turn = MOVING.lock().await;
    let moved = Stand::of(app).and_then(|stand| {
        let Some(stand) = stand else {
            return Ok(false);
        };
        let seen: Vec<_> = seen.iter().map(|seen| scaled(*seen, stand.units)).collect();
        match stand.settled().clear_of(&seen, PILL, stand.display) {
            Some(there) => stand.move_to(app, there).map(|()| true),
            None => Ok(false),
        }
    });
    moved.unwrap_or_else(|error| {
        tracing::warn!(%error, "could not move the bar out of the way");
        false
    })
}

/// The bar is above everything, so it would cover the settings. During a task
/// it stays, because it has the Stop button.
pub fn make_room(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && !agent::is_running(app)
    {
        hide(&window);
    }
}

#[tauri::command]
pub async fn hide_panel(app: AppHandle, window: WebviewWindow) {
    // First, because a system may leave the keyboard with a window that is gone.
    // Whatever the user types next would be lost.
    if timeout(TIME_TO_LEAVE, pass_on_the_keyboard(&app))
        .await
        .is_err()
    {
        tracing::warn!("the bar was put away before it had passed on the keyboard");
    }
    hide(&window);
}

/// The same for the system's own ways to close a window.
pub fn close(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(window) = app.get_webview_window(LABEL) {
            hide_panel(app, window).await;
        }
    });
}

/// Gives the keyboard, if the bar has it, to the window that the user was in
/// before: the settings, or one of another app.
async fn pass_on_the_keyboard(app: &AppHandle) {
    let to_settings = System::run(app, |platform| {
        Ok(platform.apps.ours_in_front()? && platform.apps.ours_is_next()?)
    });
    if settings_window::is_open(app) && to_settings.await.unwrap_or(false) {
        settings_window::take_the_keyboard(app);
    } else {
        give_keyboard_back(app).await;
    }
}

fn hide(window: &WebviewWindow) {
    if let Err(error) = put_away(window) {
        tracing::error!(%error, "could not hide the panel");
    }
    hidden(window.app_handle());
}

/// Nobody is there to say anything to a bar that is put away.
fn hidden(app: &AppHandle) {
    agent::nothing_is_written();
    voice::pill_hidden(app);
    has_changed(app);
}

/// The button that clears the screen is only needed where the bar is not.
fn has_changed(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { marks::settle_button(&app).await });
}
