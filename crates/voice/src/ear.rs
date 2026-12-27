//! Tells a voice from other sound.

use earshot::FRAME_SIZE;

/// After the last sound that was a voice, this many pieces still count as one.
/// Consonants such as "s" and "t" are hardly more than noise by themselves.
const LINGERS: usize = 5;
/// The model takes anything for a voice until it has heard this many frames,
/// a third of a second.
const TO_SETTLE: usize = 20;
/// How sure the model has to be, from 0 to 1. It is this sure of nearly all
/// speech, and hardly ever of loud noise, of which it is sometimes half sure.
const SURE: f32 = 0.6;

/// Whether sound is a voice. A trait, because the voices of the tests are
/// tones.
pub trait Ear: Send {
    /// Takes the next piece of sound, and says whether someone speaks in it.
    fn is_voice(&mut self, piece: &[f32]) -> bool;
}

/// Knows voices by a small model that comes with the program.
pub struct Voices {
    model: Box<earshot::Detector>,
    /// Sound that does not fill one of the model's frames yet. Those are a
    /// little shorter than the pieces that come in.
    partial: Vec<f32>,
    /// Pieces since the last one with a voice in it.
    since_voice: usize,
    /// How many frames the model has heard, up to [`TO_SETTLE`].
    heard: usize,
}

impl Default for Voices {
    fn default() -> Self {
        Self {
            model: earshot::Detector::default_boxed(),
            partial: Vec::with_capacity(2 * FRAME_SIZE),
            since_voice: LINGERS,
            heard: 0,
        }
    }
}

impl Ear for Voices {
    fn is_voice(&mut self, piece: &[f32]) -> bool {
        self.partial.extend_from_slice(piece);
        self.since_voice = self.since_voice.saturating_add(1);
        let (frames, _) = self.partial.as_chunks::<FRAME_SIZE>();
        for frame in frames {
            let is_voice = self.model.predict(*frame).as_f32() >= SURE;
            if self.heard < TO_SETTLE {
                self.heard += 1;
            } else if is_voice {
                self.since_voice = 0;
            }
        }
        let used = frames.len() * FRAME_SIZE;
        self.partial.drain(..used);
        self.since_voice <= LINGERS
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;
    use crate::{
        RATE,
        made_up::{noise, someone},
    };

    const PIECE: usize = RATE as usize / 50;

    /// Which part of four seconds counts as a voice, after a second in a quiet
    /// room.
    fn voiced(sound: impl Fn(f32) -> f32) -> f32 {
        let mut ear = Voices::default();
        let mut listen = |first: usize, count: usize, sound: &dyn Fn(f32) -> f32| {
            (first..first + count)
                .filter(|piece| {
                    let samples: Vec<f32> = (0..PIECE)
                        .map(|index| sound((piece * PIECE + index) as f32 / RATE as f32))
                        .collect();
                    ear.is_voice(&samples)
                })
                .count()
        };
        assert_eq!(listen(0, 50, &|time| noise(time) * 0.001), 0);
        listen(50, 200, &sound) as f32 / 200.0
    }

    #[test]
    fn a_voice_is_told_from_other_sound() {
        for pitch in [120.0, 210.0] {
            let part = voiced(|time| someone(pitch, time));
            assert!(part > 0.7, "{pitch}: {part}");
        }
        // A fan, a hum, typing and a whistle, all as loud as someone who
        // speaks.
        assert!(voiced(|time| noise(time) * 0.1) < 0.05);
        assert!(voiced(|time| (time * 100.0 * TAU).sin() * 0.2) < 0.05);
        assert!(voiced(|time| noise(time) * 0.5 * (-(time % 0.17) * 80.0).exp()) < 0.05);
        assert!(voiced(|time| (time * 900.0 * TAU).sin() * 0.2) < 0.05);
    }

    #[test]
    fn pieces_of_any_size_will_do() {
        let mut ear = Voices::default();
        for size in [0, 1, 255, 256, 257, 1000] {
            assert!(!ear.is_voice(&vec![0.0; size]));
            assert!(ear.partial.len() < FRAME_SIZE);
        }
    }
}
