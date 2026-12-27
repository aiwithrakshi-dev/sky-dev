//! Tells who is speaking, on this computer. A small model turns a stretch of speech into a
//! list of numbers that is much alike for the same voice, whatever it says and in whatever
//! language. Nobody can turn the numbers back into speech.

use std::{fmt, path::Path};

use crate::{WakeError, engine::VoiceEngine, files};

/// Shorter than this, nobody can be told from somebody else.
pub const SHORTEST: f32 = 0.5;

/// How a voice sounds.
#[derive(Clone, PartialEq)]
pub struct Voiceprint(Vec<f32>);

/// It says who somebody is, so it does not belong in a log.
impl fmt::Debug for Voiceprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("Voiceprint").finish_non_exhaustive()
    }
}

impl Voiceprint {
    /// `None` if these numbers are no voice.
    #[must_use]
    pub fn new(mut numbers: Vec<f32>) -> Option<Self> {
        let length = numbers
            .iter()
            .map(|number| number * number)
            .sum::<f32>()
            .sqrt();
        if !length.is_normal() {
            return None;
        }
        for number in &mut numbers {
            *number /= length;
        }
        Some(Self(numbers))
    }

    #[must_use]
    pub fn numbers(&self) -> &[f32] {
        &self.0
    }

    /// What these have in common, if they are of one person.
    #[must_use]
    pub fn of_all(prints: &[Self]) -> Option<Self> {
        let first = prints.first()?;
        let mut sum = vec![0.0; first.0.len()];
        for print in prints {
            if print.0.len() != sum.len() {
                return None;
            }
            for (sum, number) in sum.iter_mut().zip(&print.0) {
                *sum += number;
            }
        }
        Self::new(sum)
    }

    /// How much alike two voices are: 1 for the same sound, and about 0 for two people.
    #[must_use]
    pub fn likeness(&self, other: &Self) -> f32 {
        if self.0.len() != other.0.len() {
            return 0.0;
        }
        self.0
            .iter()
            .zip(&other.0)
            .map(|(one, other)| one * other)
            .sum()
    }
}

/// Knows voices. Loading takes a moment, so it is kept and shared.
pub struct People(VoiceEngine);

impl People {
    /// `folder` holds the files of `crates/wake/model`.
    pub fn load(folder: &Path) -> Result<Self, WakeError> {
        files::read(folder, files::SPEAKER)?;
        VoiceEngine::load(folder).map(Self)
    }

    /// Who speaks in this sound at 16,000 samples a second. `None` if it is too short.
    #[must_use]
    pub fn hear(&self, sound: &[f32]) -> Option<Voiceprint> {
        if sound.len() as f32 / sky_voice::RATE as f32 <= SHORTEST {
            return None;
        }
        Voiceprint::new(self.0.numbers(sound)?)
    }
}

impl fmt::Debug for People {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("People").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_are_compared_by_their_direction() {
        let print = |numbers: &[f32]| Voiceprint::new(numbers.to_vec()).unwrap();
        let (one, louder, other) = (print(&[1.0, 2.0]), print(&[2.0, 4.0]), print(&[2.0, -1.0]));
        assert!((one.likeness(&louder) - 1.0).abs() < 1e-6);
        assert!(one.likeness(&other).abs() < 1e-6);
        let both = Voiceprint::of_all(&[one.clone(), other.clone()]).unwrap();
        assert!((both.likeness(&one) - both.likeness(&other)).abs() < 1e-6);

        assert_eq!(Voiceprint::new(vec![0.0; 4]), None);
        assert_eq!(Voiceprint::new(vec![f32::NAN]), None);
        assert_eq!(Voiceprint::of_all(&[]), None);
        // Of another model.
        assert_eq!(one.likeness(&print(&[1.0])), 0.0);
        assert_eq!(Voiceprint::of_all(&[one, print(&[1.0])]), None);
    }
}
