//! This computer's screen, and the overlay that shows steps on it.

use std::{sync::Arc, time::Duration};

use serde::Serialize;
use sky_core::{
    BackgroundHands, Desktop, Observation, StepReport, leave_our_window, look_at_focus,
    look_at_screen, look_at_window,
};
use sky_platform::{Point, Rect, Result};
use tauri::{AppHandle, Emitter, WebviewWindow};
use tokio::time::sleep;

use super::Task;
use crate::{platform::System, preferences::ModeName};

/// So that the user can follow a preview.
const TIME_PER_STEP: Duration = Duration::from_millis(700);
/// Before a step that really happens.
const NOTICE: Duration = Duration::from_millis(150);
const EVENT: &str = "mark";

pub struct ScreenDesktop {
    app: AppHandle,
    overlays: Vec<WebviewWindow>,
    mode: ModeName,
    background: Arc<BackgroundHands>,
}

/// Where a step happens, in the units of one overlay's page.
#[derive(Debug, Clone, Serialize)]
struct Mark {
    x: f64,
    y: f64,
    /// The control there.
    outline: Option<Rect>,
    text: String,
}

impl ScreenDesktop {
    pub fn new(app: AppHandle, overlays: Vec<WebviewWindow>, task: &Task) -> Self {
        Self {
            app,
            overlays,
            mode: task.mode,
            background: Arc::clone(&task.background),
        }
    }

    fn in_background(&self) -> bool {
        self.mode == ModeName::Background && self.background.in_background()
    }
}

#[async_trait::async_trait]
impl Desktop for ScreenDesktop {
    async fn observe(&self) -> Result<Observation> {
        if self.in_background() {
            let background = Arc::clone(&self.background);
            System::run(&self.app, move |platform| {
                look_at_window(platform, &background)
            })
            .await
        } else {
            System::run(&self.app, look_at_screen).await
        }
    }

    async fn point_out(&self, report: &StepReport) {
        // The user is looking at something else, and may have covered it.
        if self.in_background() {
            return;
        }
        for overlay in &self.overlays {
            // `None` clears the marks of the step before.
            let mark = report
                .at
                .and_then(|at| mark(overlay, at, report).unwrap_or_default());
            if let Err(error) = overlay.emit_to(overlay.label(), EVENT, mark) {
                tracing::error!(%error, "could not draw on the overlay");
            }
        }
        sleep(if self.mode == ModeName::Preview {
            TIME_PER_STEP
        } else {
            NOTICE
        })
        .await;
    }
}

/// What a single step that was said is judged by: the window in front, and
/// the control in it that has the keyboard. No pictures are taken and nothing
/// is drawn, so it takes a few milliseconds.
pub struct KeyboardDesktop {
    app: AppHandle,
    /// The step will really happen.
    acts: bool,
}

impl KeyboardDesktop {
    pub fn new(app: AppHandle, acts: bool) -> Self {
        Self { app, acts }
    }
}

#[async_trait::async_trait]
impl Desktop for KeyboardDesktop {
    async fn observe(&self) -> Result<Observation> {
        let acts = self.acts;
        System::run(&self.app, move |platform| {
            // While the bar has the keyboard, no control behind it does, and
            // keys would go to the bar. A preview touches nothing, so it
            // judges by what there is.
            if acts {
                leave_our_window(platform)?;
            }
            Ok(look_at_focus(platform))
        })
        .await
    }

    async fn point_out(&self, _report: &StepReport) {}
}

/// `None` if the step is on another display.
fn mark(overlay: &WebviewWindow, at: Point, report: &StepReport) -> tauri::Result<Option<Mark>> {
    let corner = overlay.inner_position()?;
    let size = overlay.inner_size()?;
    let scale = overlay.scale_factor()?;
    // Windows and the overlay count in pixels, macOS counts in points.
    let unit = if cfg!(target_os = "macos") {
        scale
    } else {
        1.0
    };
    let place = |point: Point| {
        Point::new(
            (point.x * unit - f64::from(corner.x)) / scale,
            (point.y * unit - f64::from(corner.y)) / scale,
        )
    };
    let Point { x, y } = place(at);
    let page = Rect::new(
        0.0,
        0.0,
        f64::from(size.width) / scale,
        f64::from(size.height) / scale,
    );
    Ok(page.contains(Point::new(x, y)).then(|| Mark {
        x,
        y,
        outline: report.element.as_ref().map(|element| {
            let Rect {
                x,
                y,
                width,
                height,
            } = element.bounds;
            let corner = place(Point::new(x, y));
            Rect::new(
                corner.x,
                corner.y,
                width * unit / scale,
                height * unit / scale,
            )
        }),
        text: report.description.clone(),
    }))
}
