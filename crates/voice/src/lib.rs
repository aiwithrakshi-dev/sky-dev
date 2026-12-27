//! Sound in and out: the microphone, where speech starts and ends in what it
//! picks up, and the speakers.
//!
//! What is heard becomes one channel at 16 kHz, which is what speech
//! recognition wants, without what Sky-Dev plays itself. All the arithmetic is
//! apart from the devices, so it is tested without any.

mod chime;
mod detector;
mod ear;
// Only the devices use the rest of it, and other systems have none here.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
mod echo;
mod error;
#[cfg(any(windows, target_os = "macos", test))]
mod feed;
#[cfg(test)]
mod made_up;
#[cfg(any(windows, target_os = "macos"))]
mod microphone;
#[cfg(any(windows, target_os = "macos"))]
mod player;
#[cfg(any(windows, target_os = "macos", test))]
mod queue;
mod resample;
mod wav;

pub use chime::{as_wav, chime};
pub use detector::{
    Attention, Detector, Earlier, Heard, Pace, Spotted, Spotter, Spotters, Utterance,
};
pub use echo::Echo;
pub use error::VoiceError;
#[cfg(any(windows, target_os = "macos"))]
pub use microphone::{Microphone, choose_microphone, microphones};
#[cfg(any(windows, target_os = "macos"))]
pub use player::Player;
pub use resample::Resampler;

/// Samples per second of everything the microphone hands out.
pub const RATE: u32 = 16_000;
/// Samples per second of what the player takes. One channel, 16 bits.
pub const PLAY_RATE: u32 = 24_000;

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
