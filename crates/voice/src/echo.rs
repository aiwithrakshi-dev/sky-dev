//! Takes what Sky-Dev plays itself out of what the microphone picks up.

use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use sonora::{AudioProcessing, Config, StreamConfig, config::EchoCanceller};

use crate::RATE;

/// Echo is taken out in pieces of 10 ms. The library knows no other size.
const PIECE: usize = RATE as usize / 100;
/// The most that waits for the microphone. It asks every few milliseconds, so
/// more than a second means that no microphone is open.
const MOST_WAITING: usize = RATE as usize;
/// Three seconds after the last sound there is no echo of it left, in the
/// room or in a wireless speaker.
const ECHO_LASTS: usize = 300;
/// Speakers ask for sound in portions, wireless ones for up to a tenth of a
/// second at once. If nothing comes for much longer, they are closed, which is
/// silence.
const LONGEST_PORTION: usize = 30;

/// What Sky-Dev itself plays, for the microphone to leave out. Cheap to clone;
/// the player writes to it and the microphone reads it. `Echo::default()` is a
/// fresh, silent one.
#[derive(Clone, Default)]
pub struct Echo {
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    /// What was handed to the speakers and not yet seen by the microphone, at
    /// [`RATE`].
    played: Mutex<VecDeque<f32>>,
    is_broken: AtomicBool,
}

impl Echo {
    /// Whether the microphone leaves out what Sky-Dev plays. If not, it hears
    /// Sky-Dev like anybody else.
    #[must_use]
    pub fn is_working(&self) -> bool {
        !self.shared.is_broken.load(Ordering::Relaxed)
    }

    /// Notes what the speakers get, silence as well, at the moment they get it.
    pub(crate) fn play(&self, sound: &[f32]) {
        let mut played = self.played();
        played.extend(sound);
        let too_old = played.len().saturating_sub(MOST_WAITING);
        played.drain(..too_old);
    }

    /// Fills a piece with what was played next, if there is that much.
    fn next(&self, piece: &mut [f32; PIECE]) -> bool {
        let mut played = self.played();
        if played.len() < PIECE {
            return false;
        }
        for (sample, played) in piece.iter_mut().zip(played.drain(..PIECE)) {
            *sample = played;
        }
        true
    }

    fn played(&self) -> MutexGuard<'_, VecDeque<f32>> {
        self.shared
            .played
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Takes the echo out of the sound of one microphone.
///
/// The microphone and the speakers have clocks of their own, and each delivers
/// or asks when it likes. So the canceller gets everything that was played
/// since the last time, and not one piece for each piece from the microphone:
/// nothing piles up in between, and it finds out by itself how far the two are
/// apart, also when that changes.
pub struct Canceller {
    echo: Echo,
    /// `None` if it does not work here. The sound then goes through unchanged.
    processing: Option<Box<AudioProcessing>>,
    /// Sound of the microphone that does not fill a piece yet.
    partial: Vec<f32>,
    /// Pieces since the last sound that was played.
    since_sound: usize,
    /// Pieces since the speakers last asked for anything.
    since_played: usize,
}

impl Canceller {
    pub fn new(echo: Echo) -> Self {
        // Whatever is left there is older than this microphone.
        echo.played().clear();
        let mut canceller = Self {
            echo,
            processing: guarded(set_up),
            partial: Vec::with_capacity(PIECE),
            since_sound: ECHO_LASTS,
            since_played: 0,
        };
        // A first piece shows whether it works, before anything is played.
        canceller.remove(&mut [0.0; PIECE]);
        let is_broken = canceller.processing.is_none();
        canceller
            .echo
            .shared
            .is_broken
            .store(is_broken, Ordering::Relaxed);
        canceller
    }

    /// Takes sound of the microphone at [`RATE`] in pieces of any size, and
    /// adds it to `out` without the echo, up to 14 ms later. The end of each
    /// piece comes out with the next one.
    pub fn push(&mut self, mut sound: &[f32], out: &mut Vec<f32>) {
        while !sound.is_empty() {
            let missing = PIECE - self.partial.len();
            let (now, later) = sound.split_at(missing.min(sound.len()));
            self.partial.extend_from_slice(now);
            sound = later;
            if let Ok(mut piece) = <[f32; PIECE]>::try_from(self.partial.as_slice()) {
                self.partial.clear();
                self.clean(&mut piece);
                out.extend_from_slice(&piece);
            }
        }
    }

    fn clean(&mut self, piece: &mut [f32; PIECE]) {
        let mut played = [0.0; PIECE];
        self.since_sound = self.since_sound.saturating_add(1);
        self.since_played = self.since_played.saturating_add(1);
        while self.echo.next(&mut played) {
            self.since_played = 0;
            if played.iter().any(|sample| *sample != 0.0) {
                self.since_sound = 0;
            }
            if self.has_echo() {
                self.note(&played);
            }
        }
        // Without an echo there is nothing to do, which is most of the time.
        if !self.has_echo() {
            return;
        }
        if self.since_played > LONGEST_PORTION {
            self.note(&[0.0; PIECE]);
        }
        self.remove(piece);
    }

    fn has_echo(&self) -> bool {
        self.since_sound < ECHO_LASTS
    }

    /// Tells the canceller what was played.
    fn note(&mut self, played: &[f32; PIECE]) {
        let mut unchanged = [0.0; PIECE];
        self.work(|processing| {
            processing.process_render_f32(&[played.as_slice()], &mut [unchanged.as_mut_slice()])
        });
    }

    fn remove(&mut self, piece: &mut [f32; PIECE]) {
        let mut cleaned = [0.0; PIECE];
        self.work(|processing| {
            processing.process_capture_f32(&[piece.as_slice()], &mut [cleaned.as_mut_slice()])
        });
        if self.processing.is_some() {
            *piece = cleaned;
        }
    }

    /// Lets the canceller do something. If it fails, it is not asked again.
    fn work(&mut self, step: impl FnOnce(&mut AudioProcessing) -> Result<(), sonora::Error>) {
        let Some(processing) = &mut self.processing else {
            return;
        };
        if guarded(|| step(processing).ok()).is_none() {
            tracing::warn!("the echo canceller stopped, sound goes through unchanged");
            self.processing = None;
            self.echo.shared.is_broken.store(true, Ordering::Relaxed);
        }
    }
}

fn set_up() -> Option<Box<AudioProcessing>> {
    let sound = StreamConfig::new(RATE, 1);
    let config = Config {
        echo_canceller: Some(EchoCanceller::default()),
        ..Config::default()
    };
    Some(Box::new(
        AudioProcessing::builder()
            .config(config)
            .capture_config(sound)
            .render_config(sound)
            .build(),
    ))
}

/// Listening matters more than leaving out an echo. So a mistake in that
/// library must not end the thread that listens.
fn guarded<T>(step: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(step)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_up::{noise, someone};

    /// Sky-Dev in a room with somebody else.
    struct Room {
        echo: Echo,
        canceller: Canceller,
        /// How often the speakers and the microphone deliver, in samples.
        portions: [usize; 2],
        /// The clock of the speakers against the one of the microphone.
        speed: f64,
        /// How many samples were played and recorded.
        played: usize,
        recorded: usize,
    }

    /// What the microphone got and what the canceller made of it.
    struct Recording {
        before: Vec<f32>,
        after: Vec<f32>,
    }

    impl Room {
        fn new() -> Self {
            let echo = Echo::default();
            Self {
                canceller: Canceller::new(echo.clone()),
                echo,
                portions: [PIECE; 2],
                speed: 1.0,
                played: 0,
                recorded: 0,
            }
        }

        /// The speakers play one thing while someone in the room says another.
        /// Both are asked for the sound at a time.
        fn run(
            &mut self,
            seconds: f32,
            speakers: impl Fn(f32) -> f32,
            person: impl Fn(f32) -> f32,
        ) -> Recording {
            let time = |sample: usize| sample as f32 / RATE as f32;
            let end = self.recorded + (seconds * RATE as f32) as usize;
            let mut recording = Recording {
                before: Vec::new(),
                after: Vec::new(),
            };
            while self.recorded < end {
                let recorded = self.recorded + self.portions[1];
                while (self.played as f64) < recorded as f64 * self.speed {
                    let portion: Vec<f32> = (self.played..self.played + self.portions[0])
                        .map(|sample| speakers(time(sample)))
                        .collect();
                    self.echo.play(&portion);
                    self.played += self.portions[0];
                }
                let sound: Vec<f32> = (self.recorded..recorded)
                    .map(|sample| {
                        // The sound itself, and again from the wall.
                        let echo: f32 = [(0.060, 0.3), (0.071, 0.1)]
                            .iter()
                            .map(|(late, part)| speakers(time(sample) - late) * part)
                            .sum();
                        echo + person(time(sample)) + noise(time(sample)) * 0.0005
                    })
                    .collect();
                self.canceller.push(&sound, &mut recording.after);
                recording.before.extend(sound);
                self.recorded = recorded;
            }
            recording
        }
    }

    impl Recording {
        /// How much softer the end is without the echo, in decibels.
        fn softer_by(&self) -> f32 {
            let loudness = |sound: &[f32]| {
                let end = &sound[sound.len() / 2..];
                let squares: f32 = end.iter().map(|sample| sample * sample).sum();
                (squares / end.len() as f32).sqrt()
            };
            20.0 * (loudness(&self.before) / loudness(&self.after)).log10()
        }
    }

    fn sky_dev(time: f32) -> f32 {
        if time < 0.0 {
            0.0
        } else {
            someone(210.0, time)
        }
    }

    fn somebody(time: f32) -> f32 {
        // They do not say the same at the same moment.
        someone(125.0, time * 0.8 + 0.3) * 0.5
    }

    fn nobody(_: f32) -> f32 {
        0.0
    }

    #[test]
    fn what_is_played_is_left_out_and_a_voice_stays() {
        let mut room = Room::new();
        assert!(room.echo.is_working());
        let alone = room.run(4.0, sky_dev, nobody);
        assert!(alone.softer_by() > 20.0, "{} dB", alone.softer_by());
        // Now someone talks at the same time, about as loud as the echo.
        let both = room.run(3.0, sky_dev, somebody);
        assert!(both.softer_by() < 6.0, "{} dB", both.softer_by());
        // And then only they do.
        let person = room.run(3.0, nobody, somebody);
        assert!(person.softer_by().abs() < 3.0, "{} dB", person.softer_by());
        assert!(room.echo.is_working());
    }

    #[test]
    fn clocks_that_differ_and_long_portions_do_not_matter() {
        // The second is a wireless speaker.
        for (portions, speed) in [([171, 480], 1.0003), ([1600, 160], 0.9997)] {
            let mut room = Room::new();
            room.portions = portions;
            room.speed = speed;
            let alone = room.run(8.0, sky_dev, nobody);
            assert!(
                alone.softer_by() > 20.0,
                "{portions:?}: {} dB",
                alone.softer_by()
            );
            // Nothing piles up in between.
            let waiting = room.echo.played().len();
            assert!(waiting < PIECE + portions[0], "{portions:?}: {waiting}");
        }
    }

    #[test]
    fn without_an_echo_nothing_is_touched() {
        let mut room = Room::new();
        let quiet = room.run(1.0, nobody, somebody);
        assert_eq!(quiet.before, quiet.after);
        // While something is played, it is at work, ...
        let played = room.run(0.5, sky_dev, somebody);
        assert_ne!(played.before, played.after);
        // ...and a few seconds later it rests again.
        room.run(3.1, nobody, somebody);
        let quiet = room.run(1.0, nobody, somebody);
        assert_eq!(quiet.before, quiet.after);
    }

    #[test]
    fn pieces_of_any_size_come_out_whole() {
        let mut canceller = Canceller::new(Echo::default());
        let sound: Vec<f32> = (0..1000).map(|sample| sample as f32 / 1000.0).collect();
        let mut out = Vec::new();
        for piece in sound.chunks(71) {
            canceller.push(piece, &mut out);
        }
        assert_eq!(out, sound[..960]);
    }

    #[test]
    fn what_nobody_listens_to_does_not_pile_up() {
        let echo = Echo::default();
        for _ in 0..300 {
            echo.play(&[0.1; PIECE]);
        }
        assert_eq!(echo.played().len(), MOST_WAITING);
        // It is not taken for something that is played now.
        let _canceller = Canceller::new(echo.clone());
        assert!(echo.played().is_empty());
    }

    #[test]
    fn if_it_fails_the_sound_goes_through() {
        let mut room = Room::new();
        room.run(0.5, sky_dev, somebody);
        room.canceller
            .work(|_| Err(sonora::Error::StreamParameterClamped));
        assert!(!room.echo.is_working());
        // The other end of it knows as well.
        assert!(!room.echo.clone().is_working());
        let heard = room.run(0.5, sky_dev, somebody);
        assert_eq!(heard.before, heard.after);

        // Another microphone tries again.
        let _canceller = Canceller::new(room.echo.clone());
        assert!(room.echo.is_working());
    }
}
