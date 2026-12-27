//! Changes how many samples a second sound has.
//!
//! A microphone delivers what the system mixes at, usually 44,100 or 48,000
//! samples a second, and speakers want the same. Every sample that goes out is a weighted sum of the
//! samples around that moment, with weights that also remove the pitches the
//! lower rate cannot carry. Left in, those would come out as other pitches.

use std::f64::consts::PI;

use crate::RATE;

/// How far the weights reach to each side, counted in samples of the slower of
/// the two rates. More is more exact and slower.
const REACH: f64 = 12.0;
/// The highest pitch that is kept, as a part of the highest pitch that fits.
/// The rest is the room the weights need to finish cutting.
const KEPT: f64 = 0.92;
/// A rate that is no simple fraction of the other one is taken for the nearest of
/// this many. Nobody hears being off by a thousandth.
const MOST_PHASES: u64 = 1024;

/// Takes sound at one rate and gives it back at another.
pub struct Resampler {
    /// Nothing to do when the sound already has the right rate.
    filter: Option<Filter>,
}

struct Filter {
    /// For every `phases` samples that go out, `step` come in.
    step: usize,
    phases: usize,
    /// How many samples on each side of a moment count for it.
    reach: usize,
    /// For every phase, how much each of the `2 * reach` samples counts.
    weights: Vec<f32>,
    /// The samples that the next ones going out still depend on.
    sound: Vec<f32>,
    /// The next sample going out lies after `sound[at]`, `phase` parts of
    /// `phases` on the way to the sample after it.
    at: usize,
    phase: usize,
}

impl Resampler {
    /// For sound that comes in at `from` samples a second, and goes out at
    /// [`RATE`].
    #[must_use]
    pub fn new(from: u32) -> Self {
        Self::between(from, RATE)
    }

    /// For sound that comes in at `from` samples a second and goes out at `to`.
    #[must_use]
    pub fn between(from: u32, to: u32) -> Self {
        Self {
            filter: (from != to).then(|| Filter::new(from.max(1), to.max(1))),
        }
    }

    /// Takes sound in pieces of any size and adds what it becomes to `out`.
    /// The end of each piece comes out with the next one, less than a
    /// millisecond late.
    pub fn push(&mut self, sound: &[f32], out: &mut Vec<f32>) {
        match &mut self.filter {
            Some(filter) => filter.push(sound, out),
            None => out.extend_from_slice(sound),
        }
    }
}

impl Filter {
    fn new(from: u32, to: u32) -> Self {
        let (from, to) = (u64::from(from), u64::from(to));
        let shared = shared_divisor(from, to);
        let (mut step, mut phases) = (from / shared, to / shared);
        if phases > MOST_PHASES {
            step = ((from * MOST_PHASES + to / 2) / to).max(1);
            phases = MOST_PHASES;
        }
        let (step, phases) = (step as usize, phases as usize);

        // Below 1 when samples are dropped: the weights then spread over more
        // of them, and cut everything the lower rate cannot carry.
        let scale = (phases as f64 / step as f64).min(1.0);
        let reach = (REACH / scale).ceil() as usize;
        let taps = 2 * reach;
        let mut weights = Vec::with_capacity(phases * taps);
        for phase in 0..phases {
            let moment = phase as f64 / phases as f64;
            let row: Vec<f64> = (0..taps)
                .map(|tap| {
                    // How far this sample is from the moment, in samples.
                    let distance = tap as f64 + 1.0 - reach as f64 - moment;
                    wave(distance * scale * KEPT) * fade(distance / reach as f64)
                })
                .collect();
            // A steady signal comes out exactly as loud as it went in.
            let sum: f64 = row.iter().sum();
            weights.extend(row.iter().map(|weight| (weight / sum) as f32));
        }

        Self {
            step,
            phases,
            reach,
            weights,
            // Silence before the first sample, so that it has two sides too.
            sound: vec![0.0; reach - 1],
            at: reach - 1,
            phase: 0,
        }
    }

    fn push(&mut self, sound: &[f32], out: &mut Vec<f32>) {
        self.sound.extend_from_slice(sound);
        let taps = 2 * self.reach;
        while self.at + self.reach < self.sound.len() {
            let first = self.at + 1 - self.reach;
            let around = &self.sound[first..first + taps];
            let weights = &self.weights[self.phase * taps..(self.phase + 1) * taps];
            out.push(
                around
                    .iter()
                    .zip(weights)
                    .map(|(sample, weight)| sample * weight)
                    .sum(),
            );
            self.phase += self.step;
            self.at += self.phase / self.phases;
            self.phase %= self.phases;
        }
        // Nothing that goes out later reaches back further than this.
        let spare = (self.at + 1 - self.reach).min(self.sound.len());
        self.sound.drain(..spare);
        self.at -= spare;
    }
}

/// The weights that keep exactly the pitches below a limit, and reach forever.
fn wave(distance: f64) -> f64 {
    if distance.abs() < 1e-9 {
        return 1.0;
    }
    (PI * distance).sin() / (PI * distance)
}

/// Brings the weights down to nothing at the ends of the reach, smoothly.
fn fade(part: f64) -> f64 {
    if part.abs() >= 1.0 {
        return 0.0;
    }
    0.5 + 0.5 * (PI * part).cos()
}

fn shared_divisor(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PLAY_RATE;

    fn tone(rate: u32, pitch: f64, seconds: f64) -> Vec<f32> {
        (0..(f64::from(rate) * seconds) as usize)
            .map(|index| (index as f64 * pitch * 2.0 * PI / f64::from(rate)).sin() as f32)
            .collect()
    }

    fn resample(from: u32, sound: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        Resampler::new(from).push(sound, &mut out);
        out
    }

    /// How loud it is, leaving out the very start, where the silence before
    /// the sound still counts.
    fn loudness(sound: &[f32]) -> f64 {
        let sound = &sound[200..];
        let squares: f64 = sound.iter().map(|sample| f64::from(*sample).powi(2)).sum();
        (squares / sound.len() as f64).sqrt()
    }

    /// How often the sound goes from below zero to above it.
    fn waves(sound: &[f32]) -> usize {
        sound
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count()
    }

    const TONE_LOUDNESS: f64 = std::f64::consts::FRAC_1_SQRT_2;

    #[test]
    fn a_voice_pitch_comes_through_unchanged() {
        for (rate, pitch) in [
            (48_000, 440.0),
            (44_100, 1000.0),
            (96_000, 300.0),
            (22_050, 440.0),
            (8_000, 440.0),
            // No simple fraction of 16,000.
            (47_999, 440.0),
            (44_056, 440.0),
        ] {
            let out = resample(rate, &tone(rate, pitch, 1.0));
            assert!(
                (15_900..=16_000).contains(&out.len()),
                "{rate}: {} samples",
                out.len()
            );
            let loudness = loudness(&out);
            assert!(
                (loudness - TONE_LOUDNESS).abs() < 0.01,
                "{rate}: {loudness}"
            );
            let waves = waves(&out) as f64;
            assert!((waves - pitch).abs() <= 3.0, "{rate}: {waves} waves");
        }
    }

    #[test]
    fn pitches_the_lower_rate_cannot_carry_are_removed() {
        // Without the filter, 12,000 would come out as 4,000 at full loudness.
        for (rate, pitch) in [(48_000, 12_000.0), (44_100, 10_000.0), (96_000, 30_000.0)] {
            let loudness = loudness(&resample(rate, &tone(rate, pitch, 1.0)));
            assert!(loudness < 0.005, "{rate}: {loudness}");
        }
    }

    #[test]
    fn the_highest_voice_pitches_are_kept() {
        let loudness = loudness(&resample(48_000, &tone(48_000, 6000.0, 1.0)));
        assert!((loudness - TONE_LOUDNESS).abs() < 0.02, "{loudness}");
    }

    #[test]
    fn sound_at_the_right_rate_is_left_alone() {
        let sound = tone(RATE, 440.0, 0.1);
        assert_eq!(resample(RATE, &sound), sound);
    }

    #[test]
    fn speech_fits_any_speakers() {
        let speech = tone(PLAY_RATE, 1000.0, 1.0);
        for rate in [44_100, 48_000, 96_000, 192_000, 16_000, 8_000] {
            let mut out = Vec::new();
            Resampler::between(PLAY_RATE, rate).push(&speech, &mut out);
            let missing = rate as usize - out.len();
            assert!(missing <= rate as usize / 500, "{rate}: {missing} missing");
            let loudness = loudness(&out);
            assert!(
                (loudness - TONE_LOUDNESS).abs() < 0.01,
                "{rate}: {loudness}"
            );
            let waves = waves(&out) as f64;
            assert!((waves - 1000.0).abs() <= 3.0, "{rate}: {waves} waves");
        }
    }

    #[test]
    fn it_does_not_matter_how_the_sound_is_cut_up() {
        for rate in [48_000, 44_100, 8_000] {
            let sound = tone(rate, 440.0, 0.5);
            let whole = resample(rate, &sound);
            let mut resampler = Resampler::new(rate);
            let mut pieces = Vec::new();
            for piece in sound.chunks(441) {
                resampler.push(piece, &mut pieces);
            }
            resampler.push(&[], &mut pieces);
            assert_eq!(pieces, whole, "{rate}");
        }
    }

    #[test]
    fn a_steady_signal_stays_exactly_as_it_is() {
        let out = resample(44_100, &[0.25; 4410]);
        for sample in &out[100..] {
            assert!((sample - 0.25).abs() < 1e-5, "{sample}");
        }
    }
}
