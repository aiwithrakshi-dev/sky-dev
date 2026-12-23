use std::time::Instant;

use base64::{Engine, prelude::BASE64_STANDARD};
use sky_platform::{Display, Frame, Platform, Result};
use tauri::AppHandle;

use super::{CheckError, Item, Picture, Report};
use crate::platform::System;

/// The size and quality that models will be sent.
const LONGEST_EDGE: u32 = 1280;
const QUALITY: u8 = 80;
const PREVIEW_EDGE: u32 = 480;

pub async fn check(app: &AppHandle) -> std::result::Result<Report, CheckError> {
    let results = System::run(app, |platform| {
        platform
            .capture
            .displays()?
            .iter()
            .map(|display| check_display(platform, display))
            .collect::<Result<Vec<_>>>()
    })
    .await?;
    let (items, pictures) = results.into_iter().unzip();
    let mut report = Report::new(
        items,
        "Sky-Dev can see every display. These pictures stay on this computer and are not saved.",
        "A display came back blank. Make sure it is switched on and unlocked, then try again.",
    );
    report.pictures = pictures;
    Ok(report)
}

fn check_display(platform: &Platform, display: &Display) -> Result<(Item, Picture)> {
    let start = Instant::now();
    let frame = platform.capture.capture(display)?;
    let captured = start.elapsed();

    let start = Instant::now();
    let small = frame.downscaled(LONGEST_EDGE);
    let bytes = small.to_jpeg(QUALITY)?;
    let compressed = start.elapsed();

    let (width, height) = frame.size();
    let (small_width, small_height) = small.size();
    let detail = format!(
        "{width} × {height} at {:.0}%. Captured in {} ms. Shrunk to {small_width} × {small_height}, {} KB, in {} ms.",
        display.scale * 100.0,
        captured.as_millis(),
        bytes.len().div_ceil(1024),
        compressed.as_millis(),
    );
    let label = if display.primary {
        format!("{} (main)", display.name)
    } else {
        display.name.clone()
    };
    let preview = BASE64_STANDARD.encode(frame.downscaled(PREVIEW_EDGE).to_jpeg(QUALITY)?);
    Ok((
        Item::new(label.clone(), !is_blank(&small), detail),
        Picture {
            label,
            source: format!("data:image/jpeg;base64,{preview}"),
        },
    ))
}

/// Whether the whole picture is one colour.
fn is_blank(frame: &Frame) -> bool {
    let (width, height) = frame.size();
    let first = frame.pixel(0, 0);
    (0..height)
        .step_by(4)
        .flat_map(|y| (0..width).step_by(4).map(move |x| (x, y)))
        .all(|(x, y)| frame.pixel(x, y) == first)
}
