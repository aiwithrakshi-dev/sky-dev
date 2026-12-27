//! Hears the user: the microphone, and where speech starts and ends in what it
//! picks up.
//!
//! Everything becomes one channel at 16 kHz, which is what speech recognition
//! wants. [`Detector`] and [`Resampler`] are plain arithmetic, so they are
//! tested without a microphone.

mod detector;
mod error;
#[cfg(any(windows, target_os = "macos"))]
mod microphone;
mod resample;
mod wav;

pub use detector::{Detector, Heard, Pace, Utterance};
pub use error::VoiceError;
#[cfg(any(windows, target_os = "macos"))]
pub use microphone::Microphone;
pub use resample::Resampler;

/// Samples per second of the sound this crate hands out.
pub const RATE: u32 = 16_000;

/// A short, quiet tone as a WAV file, for trying out speech-to-text without
/// recording anyone.
#[must_use]
pub fn test_sound() -> Vec<u8> {
    let samples: Vec<i16> = (0..RATE)
        .map(|index| {
            let time = f64::from(index) / f64::from(RATE);
            ((time * 440.0 * std::f64::consts::TAU).sin() * 3000.0) as i16
        })
        .collect();
    wav::encode(&samples)
}
