//! When a word was said, in samples.

use sky_voice::RATE;

/// Samples that the model takes in one step: 320 ms.
const STEP: usize = RATE as usize * 320 / 1000;
/// The model looks at the sound in pieces of 40 ms, and says in which of them it
/// heard something.
const PIECE: usize = RATE as usize / 25;
const PIECES_IN_STEP: usize = STEP / PIECE;
/// After this much quiet the model begins to count anew, and does not say so.
const COUNTS_ANEW: usize = RATE as usize * 3 / 2;
/// Left in front of what is said after the name. The time of the model is where
/// a sound ends, and up to 90 ms too late for that. So nothing is cut off the
/// next word, and hardly anything of the name is left.
const MARGIN: usize = RATE as usize * 120 / 1000;

/// Counts what the model is given and what it has looked at.
#[derive(Debug, Default)]
pub(crate) struct Clock {
    heard: usize,
    /// Where the model is in the sound.
    seen: usize,
    /// Where it was when its own count began.
    begun: usize,
}

impl Clock {
    pub(crate) fn hear(&mut self, samples: usize) {
        self.heard += samples;
    }

    pub(crate) fn step(&mut self) {
        self.seen += STEP;
    }

    /// The model was told to forget what it heard. It goes on in the same sound.
    pub(crate) fn begin_again(&mut self) {
        self.begun = self.seen;
    }

    /// How many samples came after a sound that the model heard at `time`, in
    /// seconds since it began to count.
    pub(crate) fn since(&self, time: f32) -> usize {
        let pieces = (time * RATE as f32 / PIECE as f32).round() as usize;
        let mut end = self.begun + pieces * PIECE;
        if end + COUNTS_ANEW < self.seen {
            // It has counted anew, at the start of some step. A word is told
            // within one step nearly always, so this was the last one that fits.
            let in_step = pieces % PIECES_IN_STEP * PIECE;
            end = self.seen.saturating_sub(STEP) + in_step;
            // Two pieces of quiet come before a word is told.
            if end + 2 * PIECE > self.seen {
                end = end.saturating_sub(STEP);
            }
        }
        self.heard
            .saturating_sub(end.saturating_sub(MARGIN))
            .min(self.heard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After this many seconds of sound, and this many steps of the model.
    fn clock(heard: f32, steps: usize) -> Clock {
        let mut clock = Clock::default();
        clock.hear((heard * RATE as f32) as usize);
        (0..steps).for_each(|_| clock.step());
        clock
    }

    /// So many seconds since a sound, with what is left in front of the next word.
    fn seconds_since(clock: &Clock, time: f32) -> f32 {
        (clock.since(time) - MARGIN) as f32 / RATE as f32
    }

    #[test]
    fn it_knows_how_long_ago_a_sound_was() {
        assert!((seconds_since(&clock(1.6, 4), 0.8) - 0.8).abs() < 1e-3);
        // It has taken the sound, but the model has not got to all of it.
        assert!((seconds_since(&clock(2.0, 4), 1.2) - 0.8).abs() < 1e-3);
    }

    #[test]
    fn it_goes_on_counting_after_a_word_was_found() {
        let mut clock = clock(1.4, 4);
        clock.begin_again();
        clock.hear(RATE as usize);
        (0..3).for_each(|_| clock.step());
        // The model counts from 1.28 seconds on, where it was.
        assert!((seconds_since(&clock, 0.4) - (2.4 - 1.68)).abs() < 1e-3);
    }

    #[test]
    fn it_notices_that_the_model_has_begun_to_count_anew() {
        // After a pause the model says 0.16 seconds, but has been listening for 3.2.
        assert!((seconds_since(&clock(3.3, 10), 0.16) - (3.3 - 3.04)).abs() < 1e-3);
        // A word is never told in the same moment, so this one is from the step before.
        assert!((seconds_since(&clock(3.3, 10), 0.28) - (3.3 - 2.84)).abs() < 1e-3);
    }

    #[test]
    fn nothing_came_before_the_beginning() {
        let clock = clock(0.4, 1);
        assert_eq!(clock.since(0.04), (0.4 * RATE as f32) as usize);
        assert_eq!(Clock::default().since(0.0), 0);
    }
}
