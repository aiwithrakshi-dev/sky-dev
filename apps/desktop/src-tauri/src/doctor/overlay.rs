use std::time::Duration;

use sky_platform::{Display, PlatformError, Point, Rect};
use tauri::{AppHandle, WebviewWindow};
use tokio::time::sleep;

use super::{CheckError, Item, Report};
use crate::{overlay, platform::System, windows};

/// The colour of the square the test page draws in the middle of a display.
/// Keep in step with `OverlayTest.tsx`.
const SQUARE: [u8; 3] = [255, 0, 200];
/// Long enough for the change to reach the screen.
const SETTLE: Duration = Duration::from_millis(400);
/// Long enough for the user to see the square.
const SHOW: Duration = Duration::from_secs(2);
/// How far an overlay may be from the edges of its display, in screen units.
/// On Windows it leaves out one row.
const NEARLY: f64 = 2.0;

pub async fn check(app: &AppHandle) -> Result<Report, CheckError> {
    let before = reached(app).await?;
    let windows = overlay::open(app, overlay::Kind::Test)
        .await?
        .ok_or(CheckError::Stopped(
            "The overlay took too long to draw. Close some apps, then try again.",
        ))?;
    let items = compare(app, &windows).await;
    let covered = windows
        .iter()
        .map(windows::area)
        .collect::<tauri::Result<Vec<_>>>();
    let after = reached(app).await;
    sleep(SHOW).await;
    overlay::close(windows);

    let (mut items, covered) = (items?, covered?);
    for ((display, before), (_, after)) in before.into_iter().zip(after?) {
        items.push(covers(&display, &covered));
        let detail = if before == after {
            "Clicks go through it"
        } else {
            "It would take clicks"
        };
        items.push(Item::new(
            format!("In nobody's way on {}", display.name),
            before == after,
            detail,
        ));
    }
    Ok(Report::new(
        items,
        "Sky-Dev can draw over every display, clicks go through what it draws, and it leaves its own drawings out of what it sees.",
        "The overlay does not work on every display. Update your graphics driver, then try again.",
    ))
}

/// Whether one of the overlays reaches every edge of a display. What is drawn
/// there would be in the wrong place otherwise, or nowhere.
fn covers(display: &Display, overlays: &[Rect]) -> Item {
    let edges = |area: &Rect| [area.x, area.y, area.x + area.width, area.y + area.height];
    let wanted = edges(&display.bounds);
    let off = |area: &Rect| {
        let far = edges(area).into_iter().zip(wanted);
        far.map(|(is, wanted)| (is - wanted).abs())
            .fold(0.0, f64::max)
    };
    let nearest = overlays.iter().map(off).fold(f64::INFINITY, f64::min);
    let passed = nearest <= NEARLY;
    let detail = if passed {
        "To every edge".to_owned()
    } else {
        format!("An edge is {nearest:.0} away")
    };
    Item::new(format!("Covers all of {}", display.name), passed, detail)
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

/// Whether a click near the edge of each display would reach one of our own
/// windows. Asks both the system and what assistive software would find there:
/// a guide depends on both.
async fn reached(app: &AppHandle) -> Result<Vec<(Display, bool)>, CheckError> {
    let reached = System::run(app, |platform| {
        platform
            .capture
            .displays()?
            .into_iter()
            .map(|display| {
                let area = display.bounds;
                let point = Point::new(area.x + area.width * 0.03, area.center().y);
                let ours = platform.apps.ours_at(point)? == Some(true)
                    || platform.accessibility.read_at(point) == Err(PlatformError::OwnWindow);
                Ok((display, ours))
            })
            .collect()
    });
    Ok(reached.await?)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overlay_has_to_reach_every_edge() {
        let display = Display {
            id: 1,
            name: "Display 1".into(),
            bounds: Rect::new(0.0, 0.0, 1512.0, 982.0),
            scale: 2.0,
            primary: true,
        };
        let check = |overlay| covers(&display, &[Rect::new(5000.0, 0.0, 1.0, 1.0), overlay]);
        assert!(check(Rect::new(0.0, 0.0, 1512.0, 981.0)).passed);
        // Below the menu bar of a Mac, and as far over the lower edge.
        let low = check(Rect::new(0.0, 33.0, 1512.0, 982.0));
        assert!(!low.passed);
        assert_eq!(low.detail, "An edge is 33 away");
        assert!(!covers(&display, &[]).passed);
    }
}
