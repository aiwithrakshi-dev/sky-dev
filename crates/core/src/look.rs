//! Looks at a real computer.

use std::{
    thread,
    time::{Duration, Instant},
};

use sky_platform::{Platform, PlatformError, Result, Which};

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
    let (shots, window) = thread::scope(|scope| {
        let window = scope.spawn(|| platform.accessibility.read(Which::BehindOurs, LIST_TOKENS));
        let shots = shots(platform);
        let window = window
            .join()
            .unwrap_or_else(|_| Err(PlatformError::system("Reading the window", "it crashed")));
        (shots, window)
    });
    let (shots, captured, encoded) = shots?;
    tracing::info!(
        capture_ms = captured.as_millis() as u64,
        encode_ms = encoded.as_millis() as u64,
        total_ms = start.elapsed().as_millis() as u64,
        "looked"
    );
    Ok(Observation {
        shots,
        // The agent can work from the pictures alone.
        window: window
            .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
            .ok(),
        one_window: false,
    })
}

fn shots(platform: &Platform) -> Result<(Vec<Shot>, Duration, Duration)> {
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
        .collect::<Result<_>>()?;
    Ok((shots, captured, start.elapsed()))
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
        shots: Vec::new(),
        // The gate asks about what it cannot see.
        window: window
            .inspect_err(|error| tracing::warn!(%error, "could not read the window"))
            .ok(),
        one_window: false,
    }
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
