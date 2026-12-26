//! What speakers get when they ask for sound: at their own rate, and noted for
//! the microphone.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use crate::{Echo, PLAY_RATE, RATE, Resampler, queue::Queue};

/// Sound is taken from the queue in pieces of 5 ms.
const PIECE: usize = PLAY_RATE as usize / 200;

/// Fills one pair of speakers from the queue. New speakers get a new one.
pub struct Feed {
    queue: Arc<Mutex<Queue>>,
    echo: Echo,
    for_speakers: Resampler,
    for_echo: Resampler,
    /// Sound at the rate of the speakers that they did not ask for yet.
    ready: Vec<f32>,
    /// How much of `ready` they got the last time.
    used: usize,
    noted: Vec<f32>,
}

impl Feed {
    /// For speakers that take `rate` samples a second.
    pub fn new(queue: Arc<Mutex<Queue>>, echo: Echo, rate: u32) -> Self {
        Self {
            queue,
            echo,
            for_speakers: Resampler::between(PLAY_RATE, rate),
            for_echo: Resampler::between(PLAY_RATE, RATE),
            ready: Vec::new(),
            used: 0,
            noted: Vec::new(),
        }
    }

    /// The next `count` samples, one channel. They are heard after the time
    /// that the speakers are `behind`.
    pub fn next(&mut self, count: usize, behind: Duration) -> &[f32] {
        self.ready.drain(..self.used);
        let mut piece = [0.0; PIECE];
        while self.ready.len() < count {
            {
                let mut queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
                queue.set_behind(behind);
                queue.next(&mut piece);
            }
            self.for_speakers.push(&piece, &mut self.ready);
            self.noted.clear();
            self.for_echo.push(&piece, &mut self.noted);
            self.echo.play(&self.noted);
        }
        self.used = count;
        &self.ready[..count]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speakers_of_any_rate_get_everything_once() {
        for (rate, portion) in [(48_000, 480), (44_100, 512), (16_000, 1024), (24_000, 7)] {
            let queue = Arc::new(Mutex::new(Queue::default()));
            // Half a second of a steady value, which adds up to its length.
            queue.lock().unwrap().add(&[16_384; 12_000]);
            let mut feed = Feed::new(Arc::clone(&queue), Echo::default(), rate);
            let mut sum = 0.0;
            for _ in 0..rate as usize / portion {
                let sound = feed.next(portion, Duration::ZERO);
                assert_eq!(sound.len(), portion);
                sum += sound.iter().sum::<f32>();
            }
            assert!(queue.lock().unwrap().is_done());
            let seconds = sum / 0.5 / rate as f32;
            // 10 ms of fading at each end count half.
            assert!((seconds - 0.49).abs() < 0.001, "{rate}: {seconds} s");
        }
    }
}
