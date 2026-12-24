use std::time::Duration;

use sky_platform::Display;
use tauri::{AppHandle, WebviewWindow};
use tokio::time::sleep;

use super::{CheckError, Item, Report};
use crate::{overlay, platform::System};

/// The colour of the square the test page draws in the middle of a display.
/// Keep in step with `OverlayTest.tsx`.
const SQUARE: [u8; 3] = [255, 0, 200];
/// Long enough for the change to reach the screen.
const SETTLE: Duration = Duration::from_millis(400);
/// Long enough for the user to see the square.
const SHOW: Duration = Duration::from_secs(2);

pub async fn check(app: &AppHandle) -> Result<Report, CheckError> {
    let windows = overlay::open(app, overlay::Kind::Test)
        .await?
        .ok_or(CheckError::Stopped(
            "The overlay took too long to draw. Close some apps, then try again.",
        ))?;
    let items = compare(app, &windows).await;
    sleep(SHOW).await;
    overlay::close(windows);
    Ok(Report::new(
        items?,
        "Sky-Dev can draw over every display, and leaves its own drawings out of what it sees.",
        "The overlay does not work on every display. Update your graphics driver, then try again.",
    ))
}

async fn compare(app: &AppHandle, windows: &[WebviewWindow]) -> Result<Vec<Item>, CheckError> {
    let mut items = Vec::new();

    // Seeing the square first proves that it was there to be hidden. The Mac
    // capture always leaves the overlay out, so there is nothing to compare.
    if cfg!(windows) {
        for window in windows {
            window.set_content_protected(false)?;
        }
        sleep(SETTLE).await;
        items.extend(look(app).await?.into_iter().map(|(display, seen)| {
            let detail = if seen { "Visible" } else { "Not visible" };
            Item::new(format!("Drawing on {}", display.name), seen, detail)
        }));
        for window in windows {
            window.set_content_protected(true)?;
        }
    }

    sleep(SETTLE).await;
    items.extend(look(app).await?.into_iter().map(|(display, seen)| {
        let detail = if seen { "Still visible" } else { "Left out" };
        Item::new(
            format!("Hidden from Sky-Dev on {}", display.name),
            !seen,
            detail,
        )
    }));
    Ok(items)
}

/// Whether the square is visible in a capture of each display.
async fn look(app: &AppHandle) -> Result<Vec<(Display, bool)>, CheckError> {
    let seen = System::run(app, |platform| {
        platform
            .capture
            .displays()?
            .into_iter()
            .map(|display| {
                let frame = platform.capture.capture(&display)?;
                let (width, height) = frame.size();
                let middle = frame.pixel(width / 2, height / 2);
                Ok((display, middle.is_some_and(is_square)))
            })
            .collect()
    });
    Ok(seen.await?)
}

/// Colour profiles shift colours a little.
fn is_square(pixel: [u8; 3]) -> bool {
    pixel
        .iter()
        .zip(SQUARE)
        .all(|(seen, drawn)| seen.abs_diff(drawn) < 40)
}
