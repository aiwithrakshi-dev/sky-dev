//! Sound that waits to be played, and how it starts, stops and runs out
//! without a click.

use std::{collections::VecDeque, mem, time::Duration};

use crate::{PLAY_RATE, detector::level};

/// Sound gets louder and softer over 10 ms. A sudden start or end is a click.
const FADE: usize = PLAY_RATE as usize / 100;
const FADE_STEP: f32 = 1.0 / FADE as f32;
/// This much has to be there before the first sound, or has to have had the
/// time to arrive. It bridges small gaps while more comes over the network.
const HEAD_START: usize = PLAY_RATE as usize / 5;
/// Wireless speakers are behind by a few tenths of a second. Nothing is behind
/// by more than this, whatever a device claims.
const MOST_BEHIND: usize = PLAY_RATE as usize / 2;

/// One channel at [`PLAY_RATE`].
pub struct Queue {
    waiting: VecDeque<i16>,
    /// The last few milliseconds of what was stopped, on their way to silence.
    ending: VecDeque<i16>,
    /// The first sound is out, and the rest follows.
    is_flowing: bool,
    /// How long the first sound has been waiting for more.
    waited: usize,
    /// How loud the sound is on its way in or out, from 0 to 1.
    gain: f32,
    /// How long the speakers take until a sample is heard, and how much silence
    /// they got since the last sound.
    behind: usize,
    since_sound: usize,
    /// The squares of the samples since the last report, their number, and
    /// whether that report was about sound.
    squares: f32,
    loud: usize,
    was_loud: bool,
    /// How often the speakers asked for sound.
    asked: usize,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            waiting: VecDeque::new(),
            ending: VecDeque::new(),
            is_flowing: false,
            waited: 0,
            gain: 0.0,
            behind: 0,
            since_sound: MOST_BEHIND,
            squares: 0.0,
            loud: 0,
            was_loud: false,
            asked: 0,
        }
    }
}

impl Queue {
    pub fn add(&mut self, samples: &[i16]) {
        self.waiting.extend(samples);
    }

    /// Drops everything that waits. What is being played fades out.
    pub fn stop(&mut self) {
        if self.is_flowing {
            // As much as it takes from this loudness down to silence.
            self.waiting.truncate((self.gain * FADE as f32) as usize);
            mem::swap(&mut self.waiting, &mut self.ending);
        }
        self.waiting.clear();
        self.pause();
    }

    /// The speakers are gone. What waits goes to the next ones, or nowhere if
    /// there are none.
    pub fn interrupt(&mut self, is_over: bool) {
        self.ending.clear();
        if is_over {
            self.waiting.clear();
        }
        self.pause();
        self.gain = 0.0;
        self.since_sound = MOST_BEHIND;
    }

    /// The next sound starts with a head start again.
    fn pause(&mut self) {
        self.is_flowing = false;
        self.waited = 0;
    }

    /// Everything has been heard.
    pub fn is_done(&self) -> bool {
        self.waiting.is_empty() && self.ending.is_empty() && self.since_sound >= self.behind
    }

    /// How long the speakers take until what they get now is heard.
    pub fn set_behind(&mut self, behind: Duration) {
        let samples = behind.as_secs_f32() * PLAY_RATE as f32;
        self.behind = (samples as usize).min(MOST_BEHIND);
    }

    /// Goes up as long as the speakers ask for sound.
    pub fn asked(&self) -> usize {
        self.asked
    }

    /// Fills `out` with what is played next, or with silence.
    pub fn next(&mut self, out: &mut [f32]) {
        self.asked = self.asked.wrapping_add(1);
        if !self.is_flowing && self.ending.is_empty() && !self.waiting.is_empty() {
            self.waited += out.len();
            self.is_flowing = self.waiting.len().max(self.waited) >= HEAD_START;
        }
        for sample in out {
            *sample = self.sample();
        }
    }

    fn sample(&mut self) -> f32 {
        let source = if !self.ending.is_empty() {
            &mut self.ending
        } else if self.is_flowing {
            &mut self.waiting
        } else {
            self.since_sound = self.since_sound.saturating_add(1);
            return 0.0;
        };
        let left = source.len();
        let sample = source.pop_front().unwrap_or_default();
        // Nobody knows whether more will come, so the end of what is there is
        // always taken for the end.
        self.gain = if left as f32 <= self.gain * FADE as f32 + 0.5 {
            (self.gain - FADE_STEP).max(0.0)
        } else {
            (self.gain + FADE_STEP).min(1.0)
        };
        let sample = f32::from(sample) / 32_768.0 * self.gain;
        if left <= 1 {
            self.gain = 0.0;
            self.pause();
        }
        self.since_sound = 0;
        self.squares += sample * sample;
        self.loud += 1;
        sample
    }

    /// How loud it was since the last call, if there is something to tell:
    /// nothing during silence, except for one 0 when it begins.
    pub fn loudness(&mut self) -> Option<f32> {
        if self.loud > 0 {
            let loudness = (self.squares / self.loud as f32).sqrt();
            self.squares = 0.0;
            self.loud = 0;
            self.was_loud = true;
            return Some(level(loudness));
        }
        // Speakers that ask for long portions are quiet for a moment only.
        let goes_on = self.is_flowing || !self.ending.is_empty();
        (!goes_on && mem::take(&mut self.was_loud)).then_some(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOUD: i16 = 16_000;

    /// The same value all the time. A sudden start or end of it is the largest
    /// step there can be.
    fn steady(milliseconds: usize) -> Vec<i16> {
        vec![LOUD; milliseconds * PLAY_RATE as usize / 1000]
    }

    /// Plays for this long, in portions as speakers ask for them.
    fn play(queue: &mut Queue, milliseconds: usize) -> Vec<f32> {
        let mut out = vec![0.0; milliseconds * PLAY_RATE as usize / 1000];
        for portion in out.chunks_mut(120) {
            queue.next(portion);
        }
        out
    }

    /// The largest step from one sample to the next, silence around it
    /// included.
    fn largest_step(sound: &[f32]) -> f32 {
        let mut before = 0.0;
        let mut largest = 0.0_f32;
        for sample in sound.iter().chain([&0.0]) {
            largest = largest.max((sample - before).abs());
            before = *sample;
        }
        largest
    }

    /// How many samples of sound there are.
    fn played(sound: &[f32]) -> usize {
        sound.iter().filter(|sample| **sample > 0.001).count()
    }

    fn assert_no_click(sound: &[f32]) {
        let step = largest_step(sound);
        assert!(step < 0.005, "a step of {step}");
    }

    #[test]
    fn everything_is_played_without_a_click() {
        let mut queue = Queue::default();
        assert!(queue.is_done());
        queue.add(&steady(300));
        assert!(!queue.is_done());
        let sound = play(&mut queue, 400);
        assert_no_click(&sound);
        // It starts at once, because enough is there.
        assert!(sound[0] > 0.0);
        assert_eq!(sound[3600], 16_000.0 / 32_768.0);
        // The last sample is as good as silent.
        assert!(sound[7198] > 0.001);
        assert!(sound[7199] < 0.001);
        assert!(sound[7200..].iter().all(|sample| *sample == 0.0));
        assert!(queue.is_done());
    }

    #[test]
    fn a_word_that_is_shorter_than_the_head_start_is_played_too() {
        let mut queue = Queue::default();
        queue.add(&steady(50));
        assert!(play(&mut queue, 190).iter().all(|sample| *sample == 0.0));
        assert!(!queue.is_done());
        let sound = play(&mut queue, 100);
        assert_no_click(&sound);
        let played = played(&sound);
        assert!((1190..=1200).contains(&played), "{played}");
        assert!(queue.is_done());
    }

    #[test]
    fn a_gap_in_the_middle_does_not_click() {
        let mut queue = Queue::default();
        queue.add(&steady(200));
        let mut sound = play(&mut queue, 250);
        // The rest comes too late.
        queue.add(&steady(200));
        sound.extend(play(&mut queue, 300));
        // More comes while it is getting softer already.
        queue.add(&steady(200));
        sound.extend(play(&mut queue, 195));
        queue.add(&steady(200));
        sound.extend(play(&mut queue, 300));
        assert_no_click(&sound);
        let played = played(&sound);
        assert!((19_150..=19_200).contains(&played), "{played}");
    }

    #[test]
    fn stopping_is_quick_and_soft() {
        // In the middle, and while it is still getting louder.
        for before in [500, 5] {
            let mut queue = Queue::default();
            queue.add(&steady(3000));
            let mut sound = play(&mut queue, before);
            queue.stop();
            // Again, as when two reasons to stop come at once.
            queue.stop();
            let rest = play(&mut queue, 100);
            assert!(rest[FADE..].iter().all(|sample| *sample == 0.0));
            assert!(rest[0] > 0.0);
            sound.extend(rest);
            assert_no_click(&sound);
            assert!(queue.is_done());
        }
    }

    #[test]
    fn what_comes_after_stopping_is_played_from_its_start() {
        let mut queue = Queue::default();
        queue.add(&steady(1000));
        let mut sound = play(&mut queue, 300);
        queue.stop();
        queue.add(&steady(250));
        sound.extend(play(&mut queue, 500));
        assert_no_click(&sound);
        let played = played(&sound);
        // The two parts, and 10 ms between them.
        assert!((13_400..=13_440).contains(&played), "{played}");
        assert!(queue.is_done());
    }

    #[test]
    fn stopping_what_has_not_started_leaves_nothing() {
        let mut queue = Queue::default();
        queue.add(&steady(100));
        queue.stop();
        assert!(queue.is_done());
        assert!(play(&mut queue, 300).iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn it_is_done_once_the_speakers_have_caught_up() {
        let mut queue = Queue::default();
        queue.set_behind(Duration::from_millis(40));
        assert!(queue.is_done());
        queue.add(&steady(250));
        play(&mut queue, 280);
        assert!(!queue.is_done());
        play(&mut queue, 15);
        assert!(queue.is_done());
    }

    #[test]
    fn new_speakers_go_on_where_the_old_ones_ended() {
        let mut queue = Queue::default();
        queue.add(&steady(1000));
        play(&mut queue, 500);
        queue.interrupt(false);
        assert!(!queue.is_done());
        let sound = play(&mut queue, 600);
        assert_no_click(&sound);
        let played = played(&sound);
        assert!((11_995..=12_000).contains(&played), "{played}");

        queue.add(&steady(1000));
        play(&mut queue, 500);
        queue.interrupt(true);
        assert!(queue.is_done());
    }

    #[test]
    fn the_loudness_is_told_until_it_is_silent() {
        let mut queue = Queue::default();
        assert_eq!(queue.loudness(), None);
        queue.add(&steady(300));
        play(&mut queue, 100);
        let loudness = queue.loudness().unwrap();
        // Half of what is possible is 6 dB less than everything.
        assert!((0.9..0.95).contains(&loudness), "{loudness}");
        // Speakers that ask for a tenth of a second at a time say nothing in
        // between.
        assert_eq!(queue.loudness(), None);
        play(&mut queue, 300);
        assert!(queue.loudness().unwrap() > 0.8);
        assert_eq!(queue.loudness(), Some(0.0));
        assert_eq!(queue.loudness(), None);
    }
}
