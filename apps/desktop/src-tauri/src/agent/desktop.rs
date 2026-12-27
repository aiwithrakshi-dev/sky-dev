//! This computer's screen, and the overlay that shows steps on it.

use std::time::{Duration, Instant};

use serde::Serialize;
use sky_core::{Desktop, Observation, Shot, StepReport};
use sky_platform::{Platform, PlatformError, Point, Rect, Result, Whose};
use tauri::{AppHandle, Emitter, WebviewWindow};
use tokio::time::sleep;

use crate::platform::System;

/// The size and quality of the pictures that models get.
const LONGEST_EDGE: u32 = 1280;
const QUALITY: u8 = 80;
/// For the list of controls, on top of the pictures.
const LIST_TOKENS: usize = 2000;
/// So that the user can follow.
const TIME_PER_STEP: Duration = Duration::from_millis(900);
const EVENT: &str = "mark";

pub struct ScreenDesktop {
    app: AppHandle,
    overlays: Vec<WebviewWindow>,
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
    pub fn new(app: AppHandle, overlays: Vec<WebviewWindow>) -> Self {
        Self { app, overlays }
    }
}

#[async_trait::async_trait]
impl Desktop for ScreenDesktop {
    async fn observe(&self) -> Result<Observation> {
        System::run(&self.app, observe).await
    }

    async fn point_out(&self, report: &StepReport) {
        for overlay in &self.overlays {
            // `None` clears the marks of the step before.
            let mark = report
                .at
                .and_then(|at| mark(overlay, at, report).unwrap_or_default());
            if let Err(error) = overlay.emit_to(overlay.label(), EVENT, mark) {
                tracing::error!(%error, "could not draw on the overlay");
            }
        }
        sleep(TIME_PER_STEP).await;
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
        .front_window(Whose::OtherApps, LIST_TOKENS)
        .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
        .ok();
    tracing::info!(
        capture_ms = captured.as_millis() as u64,
        encode_ms = encoded.as_millis() as u64,
        read_ms = start.elapsed().as_millis() as u64,
        "looked"
    );
    Ok(Observation { shots, window })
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
