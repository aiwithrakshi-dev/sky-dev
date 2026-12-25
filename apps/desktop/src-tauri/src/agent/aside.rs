//! Keeps the agent's mouse away from Sky-Dev's own windows. Without this it
//! could press its own buttons, such as the one that gives permission.

use std::sync::Arc;

use sky_core::{Hands, Move};
use sky_platform::{PlatformError, Rect, Result};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::{panel, platform::System};

pub struct KeepsAside {
    pub app: AppHandle,
    pub hands: Arc<dyn Hands>,
}

#[async_trait::async_trait]
impl Hands for KeepsAside {
    async fn act(&self, step: &Move) -> Result<()> {
        let points = match step {
            Move::Click { at, .. } | Move::Scroll { at: Some(at), .. } => vec![*at],
            Move::Drag { from, to } => vec![*from, *to],
            // The wheel turns what is under the pointer, wherever that is.
            Move::Scroll { at: None, .. } => {
                vec![System::run(&self.app, |platform| platform.input.pointer()).await?]
            }
            _ => Vec::new(),
        };
        let mut see_through = None;
        for (label, window) in self.app.webview_windows() {
            // The overlay always lets clicks through.
            if label.starts_with("overlay-") || !window.is_visible().unwrap_or(false) {
                continue;
            }
            let area = area(&window)
                .map_err(|error| PlatformError::system("Finding our own windows", error))?;
            if points.iter().any(|point| area.contains(*point)) {
                if label != panel::LABEL {
                    return Err(PlatformError::OwnWindow);
                }
                see_through = Some(SeeThrough::new(window)?);
            }
        }
        let result = self.hands.act(step).await;
        drop(see_through);
        result
    }
}

/// Clicks go through the panel to what is behind it, until this is dropped.
/// Stopping the task drops it as well.
struct SeeThrough(WebviewWindow);

impl SeeThrough {
    fn new(window: WebviewWindow) -> Result<Self> {
        window
            .set_ignore_cursor_events(true)
            .map_err(|error| PlatformError::system("Moving the panel aside", error))?;
        Ok(Self(window))
    }
}

impl Drop for SeeThrough {
    fn drop(&mut self) {
        if let Err(error) = self.0.set_ignore_cursor_events(false) {
            tracing::error!(%error, "the panel no longer reacts to the mouse");
        }
    }
}

/// Where a window is, in screen units.
fn area(window: &WebviewWindow) -> tauri::Result<Rect> {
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
