//! The pill where the user gives tasks: type, play, pause and stop. It stays
//! above other windows and is left out of what the agent sees.

use sky_platform::PANEL_TITLE;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::{agent, settings_window, voice};

pub const LABEL: &str = "panel";
/// The pill and room for its shadow.
const WIDTH: f64 = 644.0;
/// One line. The page asks for more when it has more to show.
const HEIGHT: f64 = 84.0;
const LOWEST: f64 = 84.0;
const HIGHEST: f64 = 600.0;
/// Between the bar and the top of the display.
const MARGIN: f64 = 24.0;

/// Makes the bar, hidden until it is needed.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title(PANEL_TITLE)
        .inner_size(WIDTH, HEIGHT)
        // The page draws a rounded pill, and nothing around it.
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .content_protected(true)
        .visible(false)
        .build()?;
    if let Some(monitor) = window.primary_monitor()? {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let corner = area.position.to_logical::<f64>(scale);
        let size = area.size.to_logical::<f64>(scale);
        window.set_position(LogicalPosition::new(
            corner.x + (size.width - WIDTH) / 2.0,
            corner.y + MARGIN,
        ))?;
    }
    Ok(())
}

pub fn show(app: &AppHandle) {
    settings_window::show_window(app, LABEL);
    voice::pill_opened(app);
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

/// The page tells how much room it needs.
#[tauri::command]
pub async fn fit_panel(window: WebviewWindow, height: f64) {
    let height = height.clamp(LOWEST, HIGHEST);
    if let Err(error) = window.set_size(LogicalSize::new(WIDTH, height)) {
        tracing::error!(%error, "could not fit the panel");
    }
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
pub async fn hide_panel(window: WebviewWindow) {
    hide(&window);
}

fn hide(window: &WebviewWindow) {
    if let Err(error) = window.hide() {
        tracing::error!(%error, "could not hide the panel");
    }
    hidden(window.app_handle());
}

/// Nobody is there to say anything to a bar that is put away.
pub fn hidden(app: &AppHandle) {
    voice::pill_hidden(app);
}
