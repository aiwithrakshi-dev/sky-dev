//! What all of Sky-Dev's own windows need: where they are, and going somewhere else.
//!
//! Places are in the units of the screen. Those are pixels on Windows and points on a
//! Mac.

use sky_platform::Rect;
use tauri::{LogicalPosition, LogicalSize, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::{places::Room, platform::System};

/// Less than this is only a matter of rounding.
const SAME: f64 = 1.0;

/// Where a window is.
pub fn area(window: &WebviewWindow) -> tauri::Result<Rect> {
    let (corner, size) = (window.outer_position()?, window.outer_size()?);
    // Tauri counts in pixels everywhere.
    let unit = pixels(window.scale_factor()?);
    Ok(Rect::new(
        f64::from(corner.x) / unit,
        f64::from(corner.y) / unit,
        f64::from(size.width) / unit,
        f64::from(size.height) / unit,
    ))
}

/// Pixels to a unit of the screen, on a display with this scaling.
const fn pixels(scale: f64) -> f64 {
    if cfg!(target_os = "macos") {
        scale
    } else {
        1.0
    }
}

/// The parts of the displays that windows can use, the main one first.
pub fn rooms(window: &WebviewWindow) -> tauri::Result<Vec<Room>> {
    let main = window.primary_monitor()?.map(|monitor| *monitor.position());
    let mut monitors = window.available_monitors()?;
    monitors.sort_by_key(|monitor| Some(*monitor.position()) != main);
    Ok(monitors.iter().map(room).collect())
}

fn room(monitor: &Monitor) -> Room {
    let scale = monitor.scale_factor();
    let unit = pixels(scale);
    let area = monitor.work_area();
    Room {
        area: Rect::new(
            f64::from(area.position.x) / unit,
            f64::from(area.position.y) / unit,
            f64::from(area.size.width) / unit,
            f64::from(area.size.height) / unit,
        ),
        unit: System::page_scale(scale) / unit,
    }
}

/// Puts a window somewhere. Nobody sees it anywhere in between, or with the wrong size.
pub fn put(window: &WebviewWindow, there: Rect) -> tauri::Result<()> {
    let own = window.clone();
    window.run_on_main_thread(move || {
        if let Err(error) = put_now(&own, there) {
            tracing::warn!(%error, window = own.label(), "could not move a window");
        }
    })
}

fn put_now(window: &WebviewWindow, there: Rect) -> tauri::Result<()> {
    let now = area(window)?;
    let differs = |now: f64, there: f64| (there - now).abs() >= SAME;
    let is_resized = differs(now.width, there.width) || differs(now.height, there.height);
    let is_moved = differs(now.x, there.x) || differs(now.y, there.y);
    let Rect {
        x,
        y,
        width,
        height,
    } = there;
    if cfg!(target_os = "macos") {
        // A window that changes its height keeps its lower edge where it is, so its place
        // comes second.
        if is_resized {
            window.set_size(LogicalSize::new(width, height))?;
        }
        if is_resized || is_moved {
            window.set_position(LogicalPosition::new(x, y))?;
        }
        return Ok(());
    }
    // The lower edge stays where it is, to the pixel. Otherwise a card would creep down
    // each time it grows.
    let rounded = height.round();
    let top = (y + height).round() - rounded;
    // On a display with other scaling a window gets another size by itself, so the size
    // comes second.
    if is_moved {
        window.set_position(PhysicalPosition::new(x, top))?;
    }
    if is_resized || is_moved {
        window.set_size(PhysicalSize::new(width, rounded))?;
    }
    Ok(())
}

/// Moves a window that keeps its size.
pub fn move_to(window: &WebviewWindow, (x, y): (f64, f64)) -> tauri::Result<()> {
    if cfg!(target_os = "macos") {
        window.set_position(LogicalPosition::new(x, y))
    } else {
        window.set_position(PhysicalPosition::new(x, y))
    }
}
