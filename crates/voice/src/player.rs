//! The speakers the system has chosen, on a thread of their own.

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use cpal::{
    Device, ErrorKind, FromSample, OutputCallbackInfo, SampleFormat, SizedSample, Stream,
    StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::{Echo, VoiceError, feed::Feed, queue::Queue};

/// How long the system gets to hand over the speakers.
const PATIENCE: Duration = Duration::from_secs(5);
/// The loudness is told about 30 times a second.
const REPORT_EVERY: Duration = Duration::from_millis(33);
/// The speakers stay open this long after the last sound, because opening them
/// again takes a moment. After that they are closed, so that the computer can
/// sleep.
const KEPT_OPEN: Duration = Duration::from_secs(5);
/// Speakers that ask for nothing during this time are stuck.
const STUCK_AFTER: Duration = Duration::from_secs(2);
/// Changing the speakers this often without any sound in between is not a
/// person plugging in a headset.
const MOST_RESTARTS: usize = 5;
/// Just below 1, which is one more than whole numbers can say.
const LOUDEST: f32 = 0.999_999;

/// Plays sound that arrives in pieces. On a thread of its own, like the
/// microphone.
pub struct Player {
    shared: Arc<Shared>,
    messages: Sender<Message>,
}

struct Shared {
    queue: Arc<Mutex<Queue>>,
    problem: Mutex<Option<VoiceError>>,
}

enum Message {
    /// Something was added to the queue.
    Play,
    /// With the number of the speakers it is about.
    Failed(usize, cpal::Error),
    Close,
}

impl Player {
    /// Opens the speakers that are chosen in the system's sound settings, and
    /// follows that choice when it changes. What is played is written to
    /// `echo`, for the microphone to leave out.
    ///
    /// `tell` gets how loud it is, from 0 to 1 on the same scale as
    /// [`Heard::Level`](crate::Heard::Level), about 30 times a second while
    /// something is played, and one 0 at the end. It is called on the player's
    /// own thread, so it has to return quickly.
    ///
    /// # Errors
    /// When there are no speakers, or they cannot be used. The message says
    /// what to do.
    pub fn open(echo: Echo, tell: impl FnMut(f32) + Send + 'static) -> Result<Self, VoiceError> {
        let shared = Arc::new(Shared {
            queue: Arc::default(),
            problem: Mutex::default(),
        });
        let (messages, inbox) = mpsc::channel();
        let (ready, opened) = mpsc::sync_channel(1);
        let for_thread = Arc::clone(&shared);
        let for_device = messages.clone();
        // Opening a device can take seconds, and on a Mac a stream has to stay
        // on the thread that made it.
        thread::Builder::new()
            .name("player".to_owned())
            .spawn(move || {
                let speakers = Speakers {
                    shared: for_thread,
                    echo,
                    messages: for_device,
                    opened: 0,
                    restarts: 0,
                    output: None,
                };
                run(speakers, &inbox, &ready, tell);
            })
            .map_err(|_| VoiceError::SpeakersNoAnswer)?;
        match opened.recv_timeout(PATIENCE) {
            Ok(Ok(())) => Ok(Self { shared, messages }),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                // If the device answers after all, it is closed again at once.
                let _ = messages.send(Message::Close);
                Err(VoiceError::SpeakersNoAnswer)
            }
        }
    }

    /// Adds sound at [`PLAY_RATE`](crate::PLAY_RATE), one channel, to what is
    /// waiting.
    pub fn play(&self, samples: Vec<i16>) {
        if samples.is_empty() {
            return;
        }
        self.shared.queue().add(&samples);
        // The thread of the player only ends when the player is dropped.
        let _ = self.messages.send(Message::Play);
    }

    /// Silence within a few milliseconds, with a short fade. Drops what is
    /// waiting.
    pub fn stop(&self) {
        self.shared.queue().stop();
    }

    /// Everything that was given has been played, or there was nothing. Also if
    /// it could not be played, see [`problem`](Self::problem).
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.shared.queue().is_done()
    }

    /// Why the latest sound could not be played. `None` once the speakers work
    /// again.
    #[must_use]
    pub fn problem(&self) -> Option<VoiceError> {
        self.shared.problem().clone()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Close);
    }
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn problem(&self) -> MutexGuard<'_, Option<VoiceError>> {
        self.problem.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn run(
    mut speakers: Speakers,
    inbox: &Receiver<Message>,
    ready: &SyncSender<Result<(), VoiceError>>,
    mut tell: impl FnMut(f32),
) {
    let opened = speakers.open();
    let is_open = opened.is_ok();
    if ready.send(opened).is_err() || !is_open {
        return;
    }

    let mut next_report = Instant::now() + REPORT_EVERY;
    let mut last_sound = Instant::now();
    // Which speakers had asked for sound how often, and when that last changed.
    let mut asked = (0, 0);
    let mut last_asked = Instant::now();
    loop {
        // Closed speakers have nothing to report.
        let message = if speakers.output.is_some() {
            inbox.recv_timeout(next_report.saturating_duration_since(Instant::now()))
        } else {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match message {
            Ok(Message::Play) if speakers.output.is_none() => speakers.reopen(),
            Ok(Message::Play) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Message::Failed(which, error)) => speakers.failed(which, &error),
            Ok(Message::Close) | Err(RecvTimeoutError::Disconnected) => return,
        }
        // Opening speakers may have taken a while.
        let now = Instant::now();
        if now < next_report && speakers.output.is_some() {
            continue;
        }
        next_report = now + REPORT_EVERY;

        let (loudness, is_done, times) = {
            let mut queue = speakers.shared.queue();
            (queue.loudness(), queue.is_done(), queue.asked())
        };
        if let Some(loudness) = loudness {
            speakers.restarts = 0;
            tell(loudness);
        }
        if asked != (speakers.opened, times) {
            asked = (speakers.opened, times);
            last_asked = now;
        }
        if !is_done {
            last_sound = now;
            if speakers.output.is_some() && now.duration_since(last_asked) > STUCK_AFTER {
                tracing::warn!("the speakers ask for no sound, opening them again");
                speakers.replace();
            }
        } else if now.duration_since(last_sound) > KEPT_OPEN {
            speakers.output = None;
        }
    }
}

/// What the player's thread needs to open speakers, and the ones that are open.
struct Speakers {
    shared: Arc<Shared>,
    echo: Echo,
    messages: Sender<Message>,
    /// How many have been opened. A message about older ones means nothing.
    opened: usize,
    restarts: usize,
    /// Dropping it lets go of the device.
    output: Option<Stream>,
}

impl Speakers {
    fn failed(&mut self, which: usize, error: &cpal::Error) {
        match error.kind() {
            // A buffer came late. The next one is fine again.
            ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
            _ if which != self.opened || self.output.is_none() => {}
            // Other speakers were chosen, a headset for example, or these are
            // gone. New ones can have another rate, so everything starts over.
            kind => {
                tracing::info!(?kind, "the speakers changed");
                self.replace();
            }
        }
    }

    /// Lets go of the speakers. If something still waits to be played, the ones
    /// that are chosen now play the rest.
    fn replace(&mut self) {
        self.output = None;
        let is_done = {
            let mut queue = self.shared.queue();
            queue.interrupt(false);
            queue.is_done()
        };
        if is_done {
            return;
        }
        if self.restarts < MOST_RESTARTS {
            self.restarts += 1;
            self.reopen();
        } else {
            self.give_up(VoiceError::SpeakersLost);
        }
    }

    fn reopen(&mut self) {
        if let Err(error) = self.open() {
            tracing::warn!("the speakers could not be opened");
            self.give_up(error);
        }
    }

    /// Nobody waits for sound that will never be heard.
    fn give_up(&mut self, error: VoiceError) {
        self.restarts = 0;
        *self.shared.problem() = Some(error);
        self.shared.queue().interrupt(true);
    }

    fn open(&mut self) -> Result<(), VoiceError> {
        self.opened += 1;
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(VoiceError::NoSpeakers)?;
        // A Mac without one names one that does not exist.
        device.id().map_err(|_| VoiceError::NoSpeakers)?;
        let supported = device
            .default_output_config()
            .map_err(|error| explain(&error))?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::I8 => self.speak::<i8>(&device, config),
            SampleFormat::I16 => self.speak::<i16>(&device, config),
            SampleFormat::I24 => self.speak::<cpal::I24>(&device, config),
            SampleFormat::I32 => self.speak::<i32>(&device, config),
            SampleFormat::I64 => self.speak::<i64>(&device, config),
            SampleFormat::U8 => self.speak::<u8>(&device, config),
            SampleFormat::U16 => self.speak::<u16>(&device, config),
            SampleFormat::U24 => self.speak::<cpal::U24>(&device, config),
            SampleFormat::U32 => self.speak::<u32>(&device, config),
            SampleFormat::U64 => self.speak::<u64>(&device, config),
            SampleFormat::F32 => self.speak::<f32>(&device, config),
            SampleFormat::F64 => self.speak::<f64>(&device, config),
            other => {
                return Err(VoiceError::UnsupportedSpeakers(format!(
                    "they play {other}, which is not sound Sky-Dev can make"
                )));
            }
        }
        .map_err(|error| explain(&error))?;
        stream.play().map_err(|error| explain(&error))?;
        tracing::info!(
            rate = config.sample_rate,
            channels = config.channels,
            "the speakers are open"
        );
        self.output = Some(stream);
        *self.shared.problem() = None;
        Ok(())
    }

    /// Starts to give sound to a device that plays samples of type `T`.
    fn speak<T>(&self, device: &Device, config: StreamConfig) -> Result<Stream, cpal::Error>
    where
        T: SizedSample + FromSample<f32>,
    {
        let channels = usize::from(config.channels.max(1));
        let queue = Arc::clone(&self.shared.queue);
        let mut feed = Feed::new(queue, self.echo.clone(), config.sample_rate);
        let failures = self.messages.clone();
        let which = self.opened;
        device.build_output_stream(
            config,
            move |out: &mut [T], info: &OutputCallbackInfo| {
                let moment = info.timestamp();
                let behind = moment.playback.duration_since(moment.callback);
                let sound = feed.next(out.len() / channels, behind);
                for (together, sample) in out.chunks_exact_mut(channels).zip(sound) {
                    let sample = sample.clamp(-1.0, LOUDEST);
                    together.fill(<T as FromSample<f32>>::from_sample_(sample));
                }
            },
            move |error| {
                let _ = failures.send(Message::Failed(which, error));
            },
            None,
        )
    }
}

/// Why speakers could not be opened, in words that say what to do.
fn explain(error: &cpal::Error) -> VoiceError {
    match error.kind() {
        ErrorKind::DeviceBusy => VoiceError::SpeakersBusy,
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => VoiceError::NoSpeakers,
        _ => VoiceError::UnsupportedSpeakers(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Computers that run tests often have no speakers. Then this only shows
    /// that there is an answer. Nothing is to be heard either way.
    #[test]
    fn what_is_played_is_done_after_a_while() {
        let (tell, told) = mpsc::channel();
        let player = match Player::open(Echo::default(), move |loudness| {
            let _ = tell.send(loudness);
        }) {
            Ok(player) => player,
            Err(error) => {
                assert!(error.to_string().contains("speakers"), "{error}");
                return;
            }
        };
        assert!(player.is_done());
        player.play(Vec::new());
        assert!(player.is_done());
        player.play(vec![0; crate::PLAY_RATE as usize / 4]);
        assert!(!player.is_done());

        // Speakers that never ask for sound are given up after a while.
        let start = Instant::now();
        while !player.is_done() {
            assert!(start.elapsed() < Duration::from_secs(60), "it never ends");
            thread::sleep(Duration::from_millis(10));
        }
        if player.problem().is_none() {
            // The last thing that is told is that it is silent.
            thread::sleep(REPORT_EVERY * 5);
            assert_eq!(told.try_iter().last(), Some(0.0));
        }
        player.play(vec![0; crate::PLAY_RATE as usize]);
        player.stop();
        assert!(start.elapsed() < Duration::from_secs(60));
    }
}
