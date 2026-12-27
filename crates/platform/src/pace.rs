//! How fast the voice of the system speaks. The user decides, for everything that is said.

use std::sync::atomic::{AtomicU32, Ordering};

/// In a thousandth of its usual speed.
static SPEED: AtomicU32 = AtomicU32::new(1000);

/// 1.0 is the usual speed. Counts from the next sentence on.
pub fn set_speech_speed(speed: f32) {
    SPEED.store((speed.clamp(0.5, 2.0) * 1000.0) as u32, Ordering::Relaxed);
}

#[must_use]
pub fn speech_speed() -> f32 {
    SPEED.load(Ordering::Relaxed) as f32 / 1000.0
}
