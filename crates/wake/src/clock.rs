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
