//! The small window where the user gives tasks. It stays above other windows
//! and is left out of what the agent sees.

use sky_platform::PANEL_TITLE;
use tauri::{AppHandle, LogicalPosition, WebviewUrl, WebviewWindowBuilder};

use crate::settings_window;

pub const LABEL: &str = "panel";
const WIDTH: f64 = 400.0;
const HEIGHT: f64 = 460.0;
/// Between the panel and the edge of the display.
const MARGIN: f64 = 24.0;

/// Makes the panel, hidden until it is needed.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title(PANEL_TITLE)
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(320.0, 240.0)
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
            corner.x + size.width - WIDTH - MARGIN,
            corner.y + MARGIN,
        ))?;
    }
    Ok(())
}

pub fn show(app: &AppHandle) {
    settings_window::show_window(app, LABEL);
}
