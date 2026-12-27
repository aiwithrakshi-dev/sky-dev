//! Sound for the tests, made by arithmetic.

use std::f32::consts::TAU;

use crate::RATE;

/// Noise from -1 to 1, the same every time.
pub fn noise(time: f32) -> f32 {
    let mut mixed = (time * RATE as f32).round() as u32;
    for factor in [0x85EB_CA6B, 0xC2B2_AE35] {
        mixed = (mixed ^ (mixed >> 15)).wrapping_mul(factor);
    }
    (mixed ^ (mixed >> 16)) as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Someone who says something between "ya" and "wa" three times a second. The
/// throat gives all multiples of a low pitch, and the mouth makes some of them
/// louder.
pub fn someone(pitch: f32, time: f32) -> f32 {
    let syllable = (time * 3.0 * TAU).sin();
    let mouth = [
        (500.0 + 200.0 * syllable, 90.0),
        (1400.0 + 500.0 * syllable, 130.0),
    ];
    let sound: f32 = (1..=(3500.0 / pitch) as usize)
        .map(|multiple| {
            let height = pitch * multiple as f32;
            let loudness: f32 = mouth
                .iter()
                .map(|(middle, width)| 1.0 / (1.0 + ((height - middle) / width).powi(2)))
                .sum();
            (time * height * TAU).sin() * (loudness + 0.02)
        })
        .sum();
    sound * 0.1 * (0.6 + 0.4 * syllable)
}
