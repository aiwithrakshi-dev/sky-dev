//! The microphone, on a thread of its own.

use std::{
    sync::{
        PoisonError, RwLock,
        mpsc::{self, Receiver, Sender, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use cpal::{
    Device, ErrorKind, FromSample, InputCallbackInfo, SampleFormat, SizedSample, Stream,
    StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::{
    Attention, Detector, Earlier, Echo, Heard, Pace, Resampler, Spotters, VoiceError,
    echo::Canceller,
};

/// How long the system gets to hand over the microphone.
const PATIENCE: Duration = Duration::from_secs(5);
/// Changing device this often without any sound in between is not a person
/// plugging in a headset.
const MOST_RESTARTS: usize = 5;
/// A Mac does not tell when another microphone was chosen, so it is asked this often while
/// sound arrives.
const LOOK_AGAIN: Duration = Duration::from_secs(2);
/// When a microphone is gone, the system takes a moment to choose the next one.
const TO_CHOOSE: Duration = Duration::from_millis(300);

/// An open microphone. Sound is listened to until this is dropped.
pub struct Microphone {
    name: String,
    messages: Sender<Message>,
}

enum Message {
    /// One channel, at the rate of the device.
    Sound(Vec<f32>),
    Hold(Earlier),
    Release {
        counts: bool,
    },
    Pace(Pace),
    Attend {
        attention: Attention,
        anew: bool,
    },
    Failed(cpal::Error),
    Close,
}

impl Microphone {
    /// Opens the microphone of [`choose_microphone`], or the one that is chosen in the
    /// system's sound settings, and follows that choice when it changes. What is written to `echo` is left
    /// out of what it hears. Every word is listened to until
    /// [`attend`](Self::attend) says otherwise.
    ///
    /// `tell` is called on the microphone's own thread, so it has to return
    /// quickly.
    ///
    /// # Errors
    /// When there is no microphone, or it cannot be used. The message says
    /// what to do.
    pub fn open(
        spotters: Spotters,
        echo: Echo,
        tell: impl FnMut(Heard) + Send + 'static,
    ) -> Result<Self, VoiceError> {
        let (messages, inbox) = mpsc::channel();
        let (ready, opened) = mpsc::sync_channel(1);
        let for_device = messages.clone();
        // Opening a device can take seconds, and on a Mac a stream has to stay
        // on the thread that made it.
        thread::Builder::new()
            .name("microphone".to_owned())
            .spawn(move || run(spotters, echo, &inbox, &for_device, &ready, tell))
            .map_err(|_| VoiceError::NoAnswer)?;
        match opened.recv_timeout(PATIENCE) {
            Ok(Ok(name)) => Ok(Self { name, messages }),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                // If the device answers after all, it is closed again at once.
                let _ = messages.send(Message::Close);
                Err(VoiceError::NoAnswer)
            }
        }
    }

    /// What the system calls the microphone. People name devices after
    /// themselves, so this is for the screen and not for logs.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The talk key went down: what comes now is said to Sky-Dev, until
    /// [`release`](Self::release). `earlier` says what becomes of what someone is saying
    /// already.
    pub fn hold(&self, earlier: Earlier) {
        self.send(Message::Hold(earlier));
    }

    /// The talk key came up. `counts` says whether what was heard meanwhile does.
    pub fn release(&self, counts: bool) {
        self.send(Message::Release { counts });
    }

    pub fn set_pace(&self, pace: Pace) {
        self.send(Message::Pace(pace));
    }

    /// Changes what the microphone cares about. If someone is speaking and now
    /// everything matters, [`Heard::Started`] comes at once, and nothing of what
    /// they said so far is lost. `anew` leaves out what was heard before this: that
    /// was Sky-Dev itself.
    pub fn attend(&self, attention: Attention, anew: bool) {
        self.send(Message::Attend { attention, anew });
    }

    fn send(&self, message: Message) {
        // A microphone that failed has said so already.
        let _ = self.messages.send(message);
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.send(Message::Close);
    }
}

/// A device that is delivering sound. Dropping it lets go of the device.
struct Input {
    name: String,
    device: Device,
    resampler: Resampler,
    _stream: Stream,
}

fn run(
    spotters: Spotters,
    echo: Echo,
    inbox: &Receiver<Message>,
    messages: &Sender<Message>,
    ready: &SyncSender<Result<String, VoiceError>>,
    mut tell: impl FnMut(Heard),
) {
    let mut input = match Input::open(messages) {
        Ok(input) => input,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(input.name.clone())).is_err() {
        return;
    }

    let mut detector = Detector::new(spotters);
    let mut canceller = Canceller::new(echo.clone());
    let mut sound = Vec::new();
    let mut cleaned = Vec::new();
    let mut restarts = 0;
    let mut looked = Instant::now();
    while let Ok(message) = inbox.recv() {
        match message {
            Message::Sound(samples) => {
                restarts = 0;
                if cfg!(target_os = "macos") && looked.elapsed() >= LOOK_AGAIN {
                    looked = Instant::now();
                    if !input.is_chosen() {
                        let _ = messages.send(Message::Failed(ErrorKind::DeviceChanged.into()));
                    }
                }
                sound.clear();
                input.resampler.push(&samples, &mut sound);
                cleaned.clear();
                canceller.push(&sound, &mut cleaned);
                detector.hear(&cleaned, &mut tell);
            }
            Message::Hold(earlier) => detector.hold(earlier, &mut tell),
            Message::Release { counts } => detector.release(counts, &mut tell),
            Message::Pace(pace) => detector.set_pace(pace),
            Message::Attend { attention, anew } => detector.attend(attention, anew, &mut tell),
            Message::Failed(error) => match error.kind() {
                // A buffer came late or was lost. The next one is fine again.
                ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
                // Another device became the microphone, or this one is gone: a
                // headset for example. The next one can have another rate, so
                // everything starts over with it.
                kind @ (ErrorKind::DeviceChanged
                | ErrorKind::StreamInvalidated
                | ErrorKind::DeviceNotAvailable)
                    if restarts < MOST_RESTARTS =>
                {
                    restarts += 1;
                    tracing::info!(?kind, "the microphone changed, opening the new one");
                    // The old device is let go of before the new one is taken.
                    drop(input);
                    if kind == ErrorKind::DeviceNotAvailable {
                        thread::sleep(TO_CHOOSE);
                    }
                    input = match Input::open(messages) {
                        Ok(input) => input,
                        Err(error) => {
                            tell(Heard::Failed(error));
                            return;
                        }
                    };
                    // It stands elsewhere, so it hears the speakers differently.
                    canceller = Canceller::new(echo.clone());
                }
                kind => {
                    tracing::warn!(?kind, "the microphone stopped");
                    tell(Heard::Failed(VoiceError::Lost));
                    return;
                }
            },
            Message::Close => return,
        }
    }
}

/// The one that the user wants, by its name. `None` for the one of the system.
static CHOSEN: RwLock<Option<String>> = RwLock::new(None);

/// Takes this microphone from the next opening on. While it is not plugged in, the one of
/// the system is used.
pub fn choose_microphone(name: Option<String>) {
    *CHOSEN.write().unwrap_or_else(PoisonError::into_inner) = name;
}

/// The names of the microphones of this computer, each one once.
#[must_use]
pub fn microphones() -> Vec<String> {
    let Ok(devices) = cpal::default_host().input_devices() else {
        return Vec::new();
    };
    let mut names: Vec<_> = devices
        .map(|device| name_of(&device))
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn name_of(device: &Device) -> String {
    device
        .description()
        .map(|description| description.name().to_owned())
        .unwrap_or_default()
}

/// The device to listen through now.
fn wanted() -> Option<Device> {
    let host = cpal::default_host();
    let chosen = CHOSEN
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    chosen
        .and_then(|chosen| {
            let mut devices = host.input_devices().ok()?;
            devices.find(|device| name_of(device) == chosen)
        })
        .or_else(|| host.default_input_device())
}

impl Input {
    fn open(messages: &Sender<Message>) -> Result<Self, VoiceError> {
        let device = wanted().ok_or(VoiceError::NoMicrophone)?;
        // A Mac without a microphone names one that does not exist.
        device.id().map_err(|_| VoiceError::NoMicrophone)?;
        let name = name_of(&device);
        let supported = device
            .default_input_config()
            .map_err(|error| explain(&error))?;
        let config = supported.config();
        let stream = match supported.sample_format() {
            SampleFormat::I8 => listen::<i8>(&device, config, messages),
            SampleFormat::I16 => listen::<i16>(&device, config, messages),
            SampleFormat::I24 => listen::<cpal::I24>(&device, config, messages),
            SampleFormat::I32 => listen::<i32>(&device, config, messages),
            SampleFormat::I64 => listen::<i64>(&device, config, messages),
            SampleFormat::U8 => listen::<u8>(&device, config, messages),
            SampleFormat::U16 => listen::<u16>(&device, config, messages),
            SampleFormat::U24 => listen::<cpal::U24>(&device, config, messages),
            SampleFormat::U32 => listen::<u32>(&device, config, messages),
            SampleFormat::U64 => listen::<u64>(&device, config, messages),
            SampleFormat::F32 => listen::<f32>(&device, config, messages),
            SampleFormat::F64 => listen::<f64>(&device, config, messages),
            other => {
                return Err(VoiceError::Unsupported(format!(
                    "it records as {other}, which is not sound Sky-Dev can read"
                )));
            }
        }
        .map_err(|error| explain(&error))?;
        stream.play().map_err(|error| explain(&error))?;
        tracing::info!(
            rate = config.sample_rate,
            channels = config.channels,
            "the microphone is open"
        );
        Ok(Self {
            name,
            device,
            resampler: Resampler::new(config.sample_rate),
            _stream: stream,
        })
    }

    /// Whether this is still the microphone that it should listen through.
    fn is_chosen(&self) -> bool {
        wanted().is_none_or(|wanted| wanted == self.device)
    }
}

/// Starts to take sound from a device that records samples of type `T`.
fn listen<T>(
    device: &Device,
    config: StreamConfig,
    messages: &Sender<Message>,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let sound = messages.clone();
    let failures = messages.clone();
    device.build_input_stream(
        config,
        move |samples: &[T], _: &InputCallbackInfo| {
            // The channels of a microphone carry the same voice, so their
            // average is that voice.
            let mixed = samples
                .chunks_exact(channels)
                .map(|together| {
                    let sum: f32 = together
                        .iter()
                        .map(|sample| <f32 as FromSample<T>>::from_sample_(*sample))
                        .sum();
                    sum / channels as f32
                })
                .collect();
            let _ = sound.send(Message::Sound(mixed));
        },
        move |error| {
            let _ = failures.send(Message::Failed(error));
        },
        None,
    )
}

/// Why a device could not be opened, in words that say what to do.
fn explain(error: &cpal::Error) -> VoiceError {
    match error.kind() {
        ErrorKind::PermissionDenied => VoiceError::NotAllowed,
        ErrorKind::DeviceBusy => VoiceError::Busy,
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => VoiceError::NoMicrophone,
        _ => VoiceError::Unsupported(error.to_string()),
    }
}
