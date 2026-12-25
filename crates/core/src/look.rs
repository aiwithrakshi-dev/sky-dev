//! Looks at a real computer.

use std::{
    thread,
    time::{Duration, Instant},
};

use sky_platform::{Frame, Platform, PlatformError, Rect, Result, Which};

use crate::{BackgroundHands, Observation, Shot};

/// The size and quality of the pictures that models get.
const LONGEST_EDGE: u32 = 1280;
const QUALITY: u8 = 80;
/// For the list of controls, on top of the pictures.
const LIST_TOKENS: usize = 2000;

/// Every display, and the controls of the window in front. Blocks for a
/// moment.
pub fn look_at_screen(platform: &Platform) -> Result<Observation> {
    let start = Instant::now();
    // At the same time, because both mostly wait for the system.
    let (pictures, window) = thread::scope(|scope| {
        let window = scope.spawn(|| platform.accessibility.read(Which::BehindOurs, LIST_TOKENS));
        let pictures = pictures(platform);
        let window = window
            .join()
            .unwrap_or_else(|_| Err(PlatformError::system("Reading the window", "it crashed")));
        (pictures, window)
    });
    let (pictures, captured) = pictures?;
    // The agent can work from the pictures alone.
    let window = window
        .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
        .ok();
    let encoding = Instant::now();
    let secrets: &[Rect] = window
        .as_ref()
        .map_or(&[], |window| window.secrets.as_slice());
    let shots = (1..)
        .zip(pictures)
        .map(|(number, picture)| shot(number, picture, secrets))
        .collect::<Result<_>>()?;
    tracing::info!(
        capture_ms = captured.as_millis() as u64,
        encode_ms = encoding.elapsed().as_millis() as u64,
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

/// Every display, already as small as a model gets it.
fn pictures(platform: &Platform) -> Result<(Vec<Frame>, Duration)> {
    let start = Instant::now();
    let mut pictures = Vec::new();
    for display in platform.capture.displays()? {
        match platform.capture.capture(&display) {
            Ok(frame) => pictures.push(frame.downscaled(LONGEST_EDGE)),
            // It was unplugged a moment ago.
            Err(PlatformError::DisplayGone) => {}
            Err(error) => return Err(error),
        }
    }
    Ok((pictures, start.elapsed()))
}

/// No model gets to see what is in a field for a password or a code. Dots
/// would hide it, but some pages show it.
fn shot(number: u32, mut picture: Frame, secrets: &[Rect]) -> Result<Shot> {
    for secret in secrets {
        picture.black_out(*secret);
    }
    Shot::new(number, &picture, LONGEST_EDGE, QUALITY)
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

/// Nothing but the window that the task works in. Blocks for a moment.
pub fn look_at_window(platform: &Platform, background: &BackgroundHands) -> Result<Observation> {
    let read = |which| platform.accessibility.read(which, LIST_TOKENS);
    let mut contents = match background.window() {
        // It may have been closed by the last step.
        Some(window) => read(Which::Window(window)).or_else(|_| read(Which::BehindOurs))?,
        None => read(Which::BehindOurs)?,
    };
    background.work_in(contents.window);
    background.mark_typing(&mut contents);

    // The agent can work from the list alone.
    let shots = platform
        .capture
        .capture_window(contents.window)
        .and_then(|frame| shot(1, frame.downscaled(LONGEST_EDGE), &contents.secrets))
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
