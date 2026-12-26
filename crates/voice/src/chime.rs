//! The sounds Sky-Dev makes itself.

use crate::{PLAY_RATE, RATE, Resampler, wav};

/// D and A, five notes apart, which sounds friendly in both directions.
const NOTES: [f32; 2] = [587.33, 880.0];
/// The second note begins this long after the first, in seconds.
const APART: f32 = 0.11;
/// How long both together take.
const LENGTH: f32 = 0.42;
/// A note is at its loudest after this time...
const RISES: f32 = 0.012;
/// ...and then gets softer, to about a third in this time.
const FALLS: f32 = 0.07;
/// Much softer than speech.
const LOUDNESS: f32 = 0.11;

/// Two short, soft notes at [`PLAY_RATE`]: rising when Sky-Dev wakes, falling
/// when it goes to sleep.
#[must_use]
pub fn chime(wakes: bool) -> Vec<i16> {
    let mut notes = NOTES;
    if !wakes {
        notes.reverse();
    }
    let rate = PLAY_RATE as f32;
    (0..(LENGTH * rate) as usize)
        .map(|index| {
            let time = index as f32 / rate;
            // The last notes would ring on for a while, so everything ends
            // softly together.
            let left = ((LENGTH - time) / 0.1).min(1.0);
            let sound = note(notes[0], time) + note(notes[1], time - APART);
            (sound * left * LOUDNESS * f32::from(i16::MAX)) as i16
        })
        .collect()
}

/// A soft note, a moment after it was struck.
fn note(pitch: f32, time: f32) -> f32 {
    if time <= 0.0 {
        return 0.0;
    }
    let turn = time * pitch * std::f32::consts::TAU;
    // A little of the octave above makes it a bell and not a test tone.
    let sound = turn.sin() + 0.2 * (2.0 * turn).sin();
    sound * (time / RISES).min(1.0) * (-time / FALLS).exp()
}

/// Speech at [`PLAY_RATE`] as a WAV file at [`RATE`], for speech-to-text.
#[must_use]
pub fn as_wav(samples: &[i16]) -> Vec<u8> {
    let sound: Vec<f32> = samples
        .iter()
        .map(|sample| f32::from(*sample) / 32_768.0)
        .collect();
    let mut out = Vec::new();
    let mut resampler = Resampler::between(PLAY_RATE, RATE);
    resampler.push(&sound, &mut out);
    // The last samples wait for what comes after them, which is silence.
    resampler.push(&[0.0; PLAY_RATE as usize / 100], &mut out);
    out.truncate((samples.len() as u64 * u64::from(RATE)).div_ceil(PLAY_RATE.into()) as usize);
    let samples: Vec<i16> = out.into_iter().map(wav::to_i16).collect();
    wav::encode(&samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often the sound goes from below zero to above it.
    fn waves(sound: &[i16]) -> usize {
        sound
            .windows(2)
            .filter(|pair| pair[0] < 0 && pair[1] >= 0)
            .count()
    }

    #[test]
    fn it_rises_when_it_wakes_and_falls_when_it_sleeps() {
        for (wakes, pitches) in [(true, NOTES), (false, [NOTES[1], NOTES[0]])] {
            let sound = chime(wakes);
            // The first note alone, and the end, where the second is louder.
            let first = &sound[..(APART * PLAY_RATE as f32) as usize];
            let second = &sound[PLAY_RATE as usize / 4..PLAY_RATE as usize * 35 / 100];
            for (part, pitch) in [(first, pitches[0]), (second, pitches[1])] {
                let heard = waves(part) as f32 * PLAY_RATE as f32 / part.len() as f32;
                assert!((heard - pitch).abs() < 25.0, "{wakes}: {heard} for {pitch}");
            }
        }
    }

    #[test]
    fn it_is_short_and_soft_and_does_not_click() {
        for sound in [chime(true), chime(false)] {
            assert!(sound.len() < PLAY_RATE as usize / 2);
            assert_eq!(sound[0], 0);
            assert!(sound[sound.len() - 1].abs() < 20);
            let loudest = sound.iter().map(|sample| sample.abs()).max().unwrap();
            assert!((1500..6000).contains(&loudest), "{loudest}");
        }
    }

    #[test]
    fn speech_becomes_a_file_that_is_as_long() {
        let speech = [8000; PLAY_RATE as usize];
        let file = as_wav(&speech);
        assert_eq!(file.len(), 44 + 2 * RATE as usize);
        assert_eq!(file[24..28], RATE.to_le_bytes());
        // The middle is unchanged.
        let sample = i16::from_le_bytes([file[16_044], file[16_045]]);
        assert!((7998..=8000).contains(&sample), "{sample}");
        assert_eq!(as_wav(&[]).len(), 44);
        // A part of a sample is a whole one.
        assert_eq!(as_wav(&[0; 100]).len(), 44 + 2 * 67);
    }
}
