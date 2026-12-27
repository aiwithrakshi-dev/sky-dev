//! The voice chosen in Windows' speech settings, or one that knows another language. It
//! makes sound in memory, which Sky-Dev plays itself.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sky_platform::{PlatformError, Result, SPEECH_RATE, Speech, speech_speed};
use windows::{
    Win32::{
        Foundation::{E_OUTOFMEMORY, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Media::{
            Audio::{WAVE_FORMAT_PCM, WAVEFORMATEX},
            Speech::{
                ISpObjectToken, ISpObjectTokenCategory, ISpStream, ISpVoice, SPF_ASYNC,
                SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK, SpObjectTokenCategory, SpStream, SpVoice,
            },
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, IStream, STREAM_SEEK_END, STREAM_SEEK_SET},
            Threading::WaitForSingleObject,
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{GUID, HSTRING, PCWSTR, w},
};

use crate::worker::Worker;

/// The first words load the voice. On a busy computer that takes more than ten
/// seconds.
const TIME_TO_BEGIN: Duration = Duration::from_secs(30);
const TIME_TO_ANSWER: Duration = Duration::from_secs(2);
/// How long one look at the voice waits for it to finish. Stopping takes at
/// most this long.
const LOOK: Duration = Duration::from_millis(40);
/// Says that a format is described by a `WAVEFORMATEX`. `sapi.h` calls it
/// `SPDFID_WaveFormatEx`.
const AS_A_WAVE: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
const BYTES_PER_SAMPLE: u16 = 2;
/// One channel of 16-bit samples.
const FORMAT: WAVEFORMATEX = WAVEFORMATEX {
    wFormatTag: WAVE_FORMAT_PCM as u16,
    nChannels: 1,
    nSamplesPerSec: SPEECH_RATE,
    nAvgBytesPerSec: SPEECH_RATE * BYTES_PER_SAMPLE as u32,
    nBlockAlign: BYTES_PER_SAMPLE,
    wBitsPerSample: BYTES_PER_SAMPLE * 8,
    cbSize: 0,
};
/// Where Windows keeps its voices: the old ones, and those that come with a language
/// that the user has added.
const VOICES: [PCWSTR; 2] = [
    w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices"),
    w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices"),
];

pub struct SystemVoice {
    worker: Worker<Voice>,
    /// Held while something is being said.
    turn: Mutex<()>,
}

/// Lives on the worker's thread, as the voice has to.
#[derive(Default)]
struct Voice {
    voice: Option<ISpVoice>,
    /// The number of the language that it was loaded for. `None` for the voice that is
    /// chosen in Windows.
    language: Option<&'static str>,
    /// Where the sound goes.
    sound: Option<IStream>,
}

const HINDI: &str = "439";
const KANNADA: &str = "44B";

/// What Windows calls a language. `None` for English, which every voice of Windows
/// knows.
fn number_of(language: &str) -> Option<&'static str> {
    match language {
        "hi" => Some(HINDI),
        "kn" => Some(KANNADA),
        _ => None,
    }
}

/// Windows counts from -10, a third of the usual speed, to 10, three times of it.
fn rate(speed: f32) -> i32 {
    (10.0 * speed.log(3.0)).round() as i32
}

/// Why it says nothing in this language, and what to do about that.
fn missing(language: Option<&'static str>) -> &'static str {
    match language {
        // Microsoft has made none, so nobody has to look for one.
        Some(KANNADA) => "Windows has no voice for Kannada",
        _ => {
            "Windows has no voice for this language yet. Add one in the settings of Windows, under Time & language, then Speech"
        }
    }
}

impl SystemVoice {
    pub fn start() -> Self {
        Self {
            worker: Worker::start("Speaking"),
            turn: Mutex::new(()),
        }
    }
}

impl Speech for SystemVoice {
    fn voice(&self, text: &str, language: &str, stop: &AtomicBool) -> Result<Vec<i16>> {
        let sound = self.make(text, number_of(language), stop);
        sound.map_err(|error| match error {
            // Which has nothing to do with the app in front.
            PlatformError::TimedOut(_) => {
                PlatformError::broken_voice("the system's voice took too long")
            }
            error => error,
        })
    }
}

impl SystemVoice {
    fn make(
        &self,
        text: &str,
        language: Option<&'static str>,
        stop: &AtomicBool,
    ) -> Result<Vec<i16>> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if stop.load(Ordering::Relaxed) {
            return Ok(Vec::new());
        }
        // Windows reads up to the first zero.
        let text: Vec<u16> = text
            .encode_utf16()
            .filter(|unit| *unit != 0)
            .chain([0])
            .collect();
        let late = Arc::new(AtomicBool::new(false));
        let is_late = Arc::clone(&late);
        let begun = self.worker.run(TIME_TO_BEGIN, move |voice| {
            if !voice.knows(language).map_err(no_voice)? {
                return Err(PlatformError::NoVoice(missing(language).to_owned()));
            }
            voice.begin(&text).map_err(no_voice)?;
            // Nobody waits for it any more.
            if is_late.load(Ordering::Relaxed) {
                voice.hush().map_err(no_voice)?;
            }
            Ok(())
        });
        late.store(begun.is_err(), Ordering::Relaxed);
        begun?;
        loop {
            if stop.load(Ordering::Relaxed) {
                self.worker
                    .run(TIME_TO_ANSWER, |voice| voice.hush().map_err(no_voice))?;
                return Ok(Vec::new());
            }
            let finished = self
                .worker
                .run(TIME_TO_ANSWER, |voice| voice.finished().map_err(no_voice))?;
            if finished {
                return self
                    .worker
                    .run(TIME_TO_ANSWER, |voice| voice.take().map_err(no_voice));
            }
        }
    }
}

impl Voice {
    /// Gets a voice for a language, if it does not have it already. Returns whether
    /// there is one.
    fn knows(&mut self, language: Option<&'static str>) -> windows::core::Result<bool> {
        if self.voice.is_some() && self.language == language {
            return Ok(true);
        }
        let voice = load()?;
        if let Some(number) = language {
            let Some(token) = find(number)? else {
                return Ok(false);
            };
            // SAFETY: both belong to this thread.
            unsafe { voice.SetVoice(&token) }?;
        }
        self.voice = Some(voice);
        self.language = language;
        Ok(true)
    }

    /// The voice, which is loaded when it is first needed.
    fn voice(&mut self) -> windows::core::Result<&ISpVoice> {
        let voice = match self.voice.take() {
            Some(voice) => voice,
            None => load()?,
        };
        let voice: &ISpVoice = self.voice.insert(voice);
        Ok(voice)
    }

    /// Begins to turn the text into sound. `text` ends in a zero.
    fn begin(&mut self, text: &[u16]) -> windows::core::Result<()> {
        // SAFETY: a stream that begins empty reads nothing.
        let sound = unsafe { SHCreateMemStream(None) }.ok_or(E_OUTOFMEMORY)?;
        // SAFETY: COM is running on this thread. The format is copied, and the output
        // keeps the stream alive.
        let output = unsafe {
            let output: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
            output.SetBaseStream(&sound, &AS_A_WAVE, &FORMAT)?;
            output
        };
        let voice = self.voice()?;
        // Read as written: nothing in the text is taken for an instruction to
        // the voice.
        let flags = SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0;
        // SAFETY: the voice keeps the output alive. The text ends in a zero and outlives
        // the call, which copies it.
        unsafe {
            voice.SetOutput(&output, false)?;
            voice.SetRate(rate(speech_speed()))?;
            voice.Speak(PCWSTR(text.as_ptr()), flags as u32, None)?;
        }
        self.sound = Some(sound);
        Ok(())
    }

    /// The sound of the whole text, once it is finished.
    fn take(&mut self) -> windows::core::Result<Vec<i16>> {
        let Some(sound) = self.sound.take() else {
            return Ok(Vec::new());
        };
        let mut end = 0;
        // SAFETY: the number outlives the call.
        unsafe {
            sound.Seek(0, STREAM_SEEK_END, Some(&raw mut end))?;
            sound.Seek(0, STREAM_SEEK_SET, None)?;
        }
        let size = u32::try_from(end).map_err(|_| E_OUTOFMEMORY)?;
        let mut bytes = vec![0_u8; size as usize];
        let mut read = 0;
        // SAFETY: the buffer is as large as is said, and both outlive the call.
        unsafe { sound.Read(bytes.as_mut_ptr().cast(), size, Some(&raw mut read)) }.ok()?;
        bytes.truncate(read as usize);
        let (samples, _) = bytes.as_chunks::<2>();
        Ok(samples
            .iter()
            .map(|sample| i16::from_le_bytes(*sample))
            .collect())
    }

    /// Waits a moment for the end of the text, and returns whether it came.
    fn finished(&mut self) -> windows::core::Result<bool> {
        let voice = self.voice()?;
        // SAFETY: the voice owns the handle, and is alive for the whole call.
        let ended =
            unsafe { WaitForSingleObject(voice.SpeakCompleteEvent(), LOOK.as_millis() as u32) };
        if ended == WAIT_OBJECT_0 {
            Ok(true)
        } else if ended == WAIT_TIMEOUT {
            Ok(false)
        } else {
            Err(windows::core::Error::from_thread())
        }
    }

    /// Ends it in the middle of a word.
    fn hush(&mut self) -> windows::core::Result<()> {
        self.sound = None;
        let Some(voice) = &self.voice else {
            return Ok(());
        };
        let flags = SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0;
        // SAFETY: without a text, this only drops what is waiting.
        unsafe { voice.Speak(PCWSTR::null(), flags as u32, None) }
    }
}

fn load() -> windows::core::Result<ISpVoice> {
    // SAFETY: COM is running on this thread.
    unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL) }
}

/// The first voice that knows the language with this number.
fn find(language: &str) -> windows::core::Result<Option<ISpObjectToken>> {
    let wanted = HSTRING::from(format!("Language={language}"));
    for folder in VOICES {
        // SAFETY: COM is running on this thread, and the texts outlive the calls.
        let found = unsafe {
            let category: ISpObjectTokenCategory =
                CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
            // A computer may have none of one kind.
            if category.SetId(folder, false).is_err() {
                continue;
            }
            let Ok(voices) = category.EnumTokens(&wanted, PCWSTR::null()) else {
                continue;
            };
            let mut voice = None;
            voices.Next(1, &mut voice, None).ok().and(voice)
        };
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

fn no_voice(error: windows::core::Error) -> PlatformError {
    tracing::warn!(code = %error.code(), "the system's voice failed");
    // Windows has no words for the speech system's own errors.
    let message = error.message();
    PlatformError::broken_voice(if message.trim().is_empty() {
        format!("Windows error {}", error.code())
    } else {
        message
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_becomes_sound() {
        let voice = SystemVoice::start();
        let never = AtomicBool::new(false);
        let mut lengths = Vec::new();
        // The second one must not have anything of the first.
        for text in ["This is a sentence of eight words, exactly.", "Yes."] {
            let sound = voice.voice(text, "en", &never).unwrap();
            let seconds = sound.len() as f32 / SPEECH_RATE as f32;
            let loudest = sound.iter().map(|sample| sample.unsigned_abs()).max();
            assert!((0.2..8.0).contains(&seconds), "{text} took {seconds} s");
            assert!(loudest > Some(2000), "{text} was only {loudest:?} loud");
            lengths.push(sound.len());
        }
        assert!(lengths[0] > lengths[1], "{lengths:?}");

        let stopped = voice.voice("Nobody wants to hear this.", "en", &AtomicBool::new(true));
        assert_eq!(stopped, Ok(Vec::new()));
    }
}
