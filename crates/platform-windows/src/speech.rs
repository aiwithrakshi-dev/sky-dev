//! Speaks with the voice chosen in Windows' speech settings, or with one that knows
//! another language.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sky_platform::{PlatformError, Result, Speech};
use windows::{
    Win32::{
        Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
        Media::Speech::{
            ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SPF_ASYNC, SPF_IS_NOT_XML,
            SPF_PURGEBEFORESPEAK, SpObjectTokenCategory, SpVoice,
        },
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Threading::WaitForSingleObject,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::worker::Worker;

/// The first words load the voice. On a busy computer that takes more than ten
/// seconds.
const TIME_TO_BEGIN: Duration = Duration::from_secs(30);
const TIME_TO_ANSWER: Duration = Duration::from_secs(2);
/// How long one look at the voice waits for it to finish. Stopping takes at
/// most this long.
const LOOK: Duration = Duration::from_millis(40);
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
}

/// What Windows calls a language. `None` for English, which every voice of Windows
/// knows.
fn number_of(language: &str) -> Option<&'static str> {
    match language {
        "hi" => Some("439"),
        "kn" => Some("44B"),
        _ => None,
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
    fn say(&self, text: &str, language: &str, stop: &AtomicBool) -> Result<()> {
        let said = self.speak(text, number_of(language), stop);
        said.map_err(|error| match error {
            // Which has nothing to do with the app in front.
            PlatformError::TimedOut(_) => {
                PlatformError::NoVoice("the system's voice took too long".to_owned())
            }
            error => error,
        })
    }
}

impl SystemVoice {
    fn speak(&self, text: &str, language: Option<&'static str>, stop: &AtomicBool) -> Result<()> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if stop.load(Ordering::Relaxed) {
            return Ok(());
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
                return Err(PlatformError::NoVoice(
                    "Windows has no voice for this language. Look for one in the settings of Windows, under Time & language, then Speech"
                        .to_owned(),
                ));
            }
            voice.begin(&text).map_err(no_voice)?;
            // By now nobody expects to hear it, and Sky-Dev would take it for
            // somebody else.
            if is_late.load(Ordering::Relaxed) {
                voice.hush().map_err(no_voice)?;
            }
            Ok(())
        });
        late.store(begun.is_err(), Ordering::Relaxed);
        begun?;
        loop {
            if stop.load(Ordering::Relaxed) {
                return self
                    .worker
                    .run(TIME_TO_ANSWER, |voice| voice.hush().map_err(no_voice));
            }
            let finished = self
                .worker
                .run(TIME_TO_ANSWER, |voice| voice.finished().map_err(no_voice))?;
            if finished {
                return Ok(());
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

    /// Begins to say the text, in place of whatever was being said. `text`
    /// ends in a zero.
    fn begin(&mut self, text: &[u16]) -> windows::core::Result<()> {
        let voice = self.voice()?;
        // Read as written: nothing in the text is taken for an instruction to
        // the voice.
        let flags = SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0;
        // SAFETY: the text ends in a zero and outlives the call, which copies
        // it.
        unsafe { voice.Speak(PCWSTR(text.as_ptr()), flags as u32, None) }
    }

    /// Waits a moment for the end of what is being said, and returns whether
    /// it came.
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

    /// Ends what is being said, in the middle of a word.
    fn hush(&mut self) -> windows::core::Result<()> {
        let Some(voice) = &self.voice else {
            return Ok(());
        };
        let flags = SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0;
        // SAFETY: without a text, this only drops what is waiting to be said.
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
    let reason = message.trim_end_matches(['.', '\r', '\n', ' ']);
    PlatformError::NoVoice(if reason.is_empty() {
        format!("Windows error {}", error.code())
    } else {
        reason.to_owned()
    })
}
