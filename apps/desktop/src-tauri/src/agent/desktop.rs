//! This computer's screen, and the overlay that shows steps on it.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serde::Serialize;
use sky_core::{BackgroundHands, Desktop, Observation, Shot, StepReport};
use sky_platform::{Platform, PlatformError, Point, Rect, Result, Which};
use tauri::{AppHandle, Emitter, WebviewWindow};
use tokio::time::sleep;

use super::Task;
use crate::{platform::System, preferences::ModeName};

/// The size and quality of the pictures that models get.
const LONGEST_EDGE: u32 = 1280;
const QUALITY: u8 = 80;
/// For the list of controls, on top of the pictures.
const LIST_TOKENS: usize = 2000;
/// So that the user can follow a preview.
const TIME_PER_STEP: Duration = Duration::from_millis(900);
/// Before a step that really happens.
const NOTICE: Duration = Duration::from_millis(300);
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
                observe_window(platform, &background)
            })
            .await
        } else {
            System::run(&self.app, observe).await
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

fn observe(platform: &Platform) -> Result<Observation> {
    let start = Instant::now();
    let mut frames = Vec::new();
    for display in platform.capture.displays()? {
        match platform.capture.capture(&display) {
            Ok(frame) => frames.push(frame),
            // It was unplugged a moment ago.
            Err(PlatformError::DisplayGone) => {}
            Err(error) => return Err(error),
        }
    }
    let captured = start.elapsed();

    let start = Instant::now();
    let shots = (1..)
        .zip(&frames)
        .map(|(number, frame)| Shot::new(number, frame, LONGEST_EDGE, QUALITY))
        .collect::<Result<Vec<_>>>()?;
    let encoded = start.elapsed();

    let start = Instant::now();
    // The agent can work from the pictures alone.
    let window = platform
        .accessibility
        .read(Which::BehindOurs, LIST_TOKENS)
        .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
        .ok();
    tracing::info!(
        capture_ms = captured.as_millis() as u64,
        encode_ms = encoded.as_millis() as u64,
        read_ms = start.elapsed().as_millis() as u64,
        "looked"
    );
    Ok(Observation {
        shots,
        window,
        one_window: false,
    })
}

/// Looks at nothing but the window the task works in.
fn observe_window(platform: &Platform, background: &BackgroundHands) -> Result<Observation> {
    let read = |which| platform.accessibility.read(which, LIST_TOKENS);
    let behind_ours = || read(Which::BehindOurs);
    let mut contents = match background.window() {
        // It may have been closed by the last step.
        Some(window) => read(Which::Window(window)).or_else(|_| behind_ours())?,
        None => behind_ours()?,
    };
    background.work_in(contents.window);
    background.mark_typing(&mut contents);

    // The agent can work from the list alone.
    let shots = platform
        .capture
        .capture_window(contents.window)
        .and_then(|frame| Shot::new(1, &frame, LONGEST_EDGE, QUALITY))
        .inspect_err(|error| tracing::warn!(%error, "could not see the window"))
        .into_iter()
        .collect();
    Ok(Observation {
        shots,
        window: Some(contents),
        one_window: true,
    })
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
