//! Looks at a real computer.

use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use sky_platform::{Frame, Platform, PlatformError, Rect, Result, Which, WindowContents};

use crate::{BackgroundHands, Observation, Shot};

/// The size and quality of the pictures that models get.
const QUALITY: u8 = 80;

/// Where fields for passwords and codes were at the last look.
///
/// A picture is not taken at the very moment in which the window is read. A
/// page that goes on by itself after the last digit may be gone when it is
/// read, and still be in the picture.
#[derive(Debug, Default)]
pub struct Secrets(Mutex<Vec<Rect>>);

impl Secrets {
    /// What has to be black in the pictures: every such field that is there
    /// now, or was at the last look. Without a window nobody knows, so what is
    /// known stays.
    fn areas(&self, window: Option<&WindowContents>) -> Vec<Rect> {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut areas = last.clone();
        if let Some(window) = window {
            last.clone_from(&window.secrets);
            areas.extend(&window.secrets);
        }
        areas
    }
}

/// Every display, and the controls of the window in front. Blocks for a
/// moment.
///
/// `longest_edge` is how large a picture may be, in pixels.
pub fn look_at_screen(
    platform: &Platform,
    secrets: &Secrets,
    longest_edge: u32,
) -> Result<Observation> {
    let start = Instant::now();
    // At the same time, because both mostly wait for the system.
    let (pictures, window) = thread::scope(|scope| {
        let window = scope.spawn(|| platform.accessibility.read(Which::BehindOurs));
        let pictures = pictures(platform, longest_edge);
        let window = window
            .join()
            .unwrap_or_else(|_| Err(PlatformError::system("Reading the window", "it crashed")));
        (pictures, window)
    });
    let (pictures, captured, shrunk) = pictures?;
    // The agent can work from the pictures alone.
    let window = window
        .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
        .ok();
    let encoding = Instant::now();
    let secrets = secrets.areas(window.as_ref());
    let shots = (1..)
        .zip(pictures)
        .map(|(number, picture)| shot(number, picture, &secrets, longest_edge))
        .collect::<Result<_>>()?;
    tracing::info!(
        capture_ms = captured.as_millis() as u64,
        encode_ms = (shrunk + encoding.elapsed()).as_millis() as u64,
        total_ms = start.elapsed().as_millis() as u64,
        "looked"
    );
    Ok(Observation {
        shots,
        window,
        one_window: false,
        pointer: platform
            .input
            .pointer()
            .inspect_err(|error| tracing::debug!(%error, "could not tell where the pointer is"))
            .ok(),
    })
}

/// Every display, already as small as a model gets it, with the time for
/// taking the pictures and for making them small.
fn pictures(platform: &Platform, longest_edge: u32) -> Result<(Vec<Frame>, Duration, Duration)> {
    let start = Instant::now();
    let mut shrunk = Duration::ZERO;
    let mut pictures = Vec::new();
    for display in platform.capture.displays()? {
        match platform.capture.capture(&display) {
            Ok(frame) => {
                let start = Instant::now();
                pictures.push(frame.downscaled(longest_edge));
                shrunk += start.elapsed();
            }
            // It was unplugged a moment ago.
            Err(PlatformError::DisplayGone) => {}
            Err(error) => return Err(error),
        }
    }
    Ok((pictures, start.elapsed().saturating_sub(shrunk), shrunk))
}

/// No model gets to see what is in a field for a password or a code. Dots
/// would hide it, but some pages show it.
fn shot(number: u32, mut picture: Frame, secrets: &[Rect], longest_edge: u32) -> Result<Shot> {
    for secret in secrets {
        picture.black_out(*secret);
    }
    Shot::new(number, &picture, longest_edge, QUALITY)
}

/// What a key press is judged by: the window that gets it, and the control
/// there that has the keyboard. No pictures and no list of controls, so it
/// takes a few milliseconds. While one of Sky-Dev's own windows has the
/// keyboard, no control behind it does: see
/// [`leave_our_window`](crate::leave_our_window).
pub fn look_at_focus(platform: &Platform) -> Observation {
    let start = Instant::now();
    let window = platform.accessibility.read_focus(Which::BehindOurs);
    tracing::info!(
        total_ms = start.elapsed().as_millis() as u64,
        "looked at what has the keyboard"
    );
    Observation {
        // The gate asks about what it cannot see.
        window: window
            .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
            .ok(),
        ..Observation::default()
    }
}

/// What a click is judged by that happens where the pointer is: the one
/// control there. As quick as [`look_at_focus`]. Fails with
/// [`PlatformError::OwnWindow`] while it is on one of Sky-Dev's own windows.
pub fn look_at_pointer(platform: &Platform) -> Result<Observation> {
    let start = Instant::now();
    let pointer = platform.input.pointer()?;
    let window = platform.accessibility.read_at(pointer);
    tracing::info!(
        total_ms = start.elapsed().as_millis() as u64,
        "looked at what is under the pointer"
    );
    if window == Err(PlatformError::OwnWindow) {
        return Err(PlatformError::OwnWindow);
    }
    Ok(Observation {
        // The gate asks about what it cannot see.
        window: window
            .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
            .ok(),
        pointer: Some(pointer),
        ..Observation::default()
    })
}

/// Nothing but the window that the task works in. While that one cannot be
/// read there is nothing to see: the window in front is the user's own. Blocks
/// for a moment.
pub fn look_at_window(
    platform: &Platform,
    background: &BackgroundHands,
    secrets: &Secrets,
    longest_edge: u32,
) -> Result<Observation> {
    let read = |which| platform.accessibility.read(which);
    let mut contents = match background.window() {
        Some(window) => match read(Which::Window(window)) {
            Ok(contents) => contents,
            Err(error) => {
                tracing::warn!(error = error.for_log(), "could not read the window");
                return Ok(Observation {
                    one_window: true,
                    ..Observation::default()
                });
            }
        },
        None => read(Which::BehindOurs)?,
    };
    background.work_in(contents.window);
    background.mark_typing(&mut contents);

    // The agent can work from the list alone.
    let secrets = secrets.areas(Some(&contents));
    let shots = platform
        .capture
        .capture_window(contents.window)
        .and_then(|frame| shot(1, frame.downscaled(longest_edge), &secrets, longest_edge))
        .inspect_err(|error| tracing::warn!(%error, "could not see the window"))
        .into_iter()
        .collect();
    Ok(Observation {
        shots,
        window: Some(contents),
        one_window: true,
        pointer: None,
    })
}

#[cfg(test)]
mod tests {
    use sky_platform::WindowId;

    use super::*;

    #[test]
    fn a_code_stays_black_while_the_page_changes() {
        let code = Rect::new(100.0, 200.0, 80.0, 20.0);
        let pin = Rect::new(300.0, 200.0, 80.0, 20.0);
        let window = |secrets: &[Rect]| WindowContents {
            secrets: secrets.to_vec(),
            ..WindowContents::withheld(WindowId(1), "Browser".into())
        };
        let known = Secrets::default();
        assert_eq!(known.areas(Some(&window(&[]))), []);
        assert_eq!(known.areas(Some(&window(&[code]))), [code]);
        // The window could not be read, and then the next page is there.
        assert_eq!(known.areas(None), [code]);
        assert_eq!(known.areas(Some(&window(&[pin]))), [code, pin]);
        // The page before it is gone from the pictures as well by now.
        assert_eq!(known.areas(Some(&window(&[]))), [pin]);
        assert_eq!(known.areas(None), []);
    }
}
