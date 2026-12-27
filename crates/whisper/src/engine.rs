//! What runs a model. On the systems Sky-Dev is made for that is whisper.cpp,
//! on the processor.

use std::sync::atomic::AtomicBool;

use crate::WhisperError;

/// A model in memory.
pub(crate) trait Engine: Send {
    /// Writes down what is said in `sound`. `language` is a code such as "en",
    /// or `None` if the model has to find it out. `stop` ends it early, with
    /// [`WhisperError::Cancelled`].
    fn hear(
        &mut self,
        sound: &[f32],
        language: Option<&str>,
        stop: &AtomicBool,
    ) -> Result<String, WhisperError>;
}

/// A language the models know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// Such as "en".
    pub code: &'static str,
    /// Its English name.
    pub name: String,
}

#[cfg(any(all(windows, target_arch = "x86_64"), target_os = "macos"))]
pub(crate) use here::load;
#[cfg(any(all(windows, target_arch = "x86_64"), target_os = "macos"))]
pub use here::{check, languages};

#[cfg(not(any(all(windows, target_arch = "x86_64"), target_os = "macos")))]
pub(crate) use elsewhere::load;
#[cfg(not(any(all(windows, target_arch = "x86_64"), target_os = "macos")))]
pub use elsewhere::{check, languages};

#[cfg(any(all(windows, target_arch = "x86_64"), target_os = "macos"))]
mod here {
    use std::{
        ffi::{c_int, c_void},
        num::NonZero,
        sync::atomic::{AtomicBool, Ordering},
        thread::available_parallelism,
    };

    use whisper_rs::{
        FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    };

    use super::{Engine, Language};
    use crate::WhisperError;

    /// With more threads whisper.cpp is hardly faster, and the rest of the
    /// computer has to wait.
    const MOST_THREADS: usize = 8;
    const RATE: usize = 16_000;
    /// The model looks at 30 seconds of sound, which are 1500 steps, also if somebody has
    /// only said "stop". That is nearly all of the work. So it gets as many as there is
    /// sound, and some more, because it gets words wrong if they end where it ends.
    const STEPS: usize = 1500;
    const STEPS_A_SECOND: usize = 50;
    const MORE_STEPS: usize = 128;
    const FEWEST_STEPS: usize = 512;
    /// Only the file of the smallest model has fewer bytes.
    const SMALL: usize = 100_000_000;

    /// Whether this computer can turn speech into text by itself.
    ///
    /// Everything that touches the engine asks this first. The engine is built
    /// for these processors, and any other would end Sky-Dev in the middle of
    /// a calculation.
    pub fn check() -> Result<(), WhisperError> {
        #[cfg(target_arch = "x86_64")]
        let fits = is_x86_feature_detected!("avx2")
            && is_x86_feature_detected!("fma")
            && is_x86_feature_detected!("f16c")
            && is_x86_feature_detected!("bmi1")
            && is_x86_feature_detected!("bmi2")
            && is_x86_feature_detected!("lzcnt");
        #[cfg(not(target_arch = "x86_64"))]
        let fits = true;
        if fits {
            Ok(())
        } else {
            Err(WhisperError::Processor)
        }
    }

    /// The languages the models know, in the order of their names.
    #[must_use]
    pub fn languages() -> Vec<Language> {
        let mut languages: Vec<Language> = (0..=whisper_rs::get_lang_max_id())
            .filter_map(|id| {
                let code = whisper_rs::get_lang_str(id)?;
                let mut name = whisper_rs::get_lang_str_full(id)?.to_owned();
                // whisper.cpp writes them without a capital letter.
                if let Some(first) = name.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                Some(Language { code, name })
            })
            .collect();
        languages.sort_by(|a, b| a.name.cmp(&b.name));
        languages
    }

    /// Reads a model. `bytes` is not needed any more afterwards.
    pub(crate) fn load(bytes: &[u8]) -> Result<Box<dyn Engine>, WhisperError> {
        check()?;
        // Otherwise whisper.cpp writes what it does to the terminal.
        whisper_rs::install_logging_hooks();
        let state =
            WhisperContext::new_from_buffer_with_params(bytes, WhisperContextParameters::default())
                .and_then(|context| context.create_state())
                .map_err(broken)?;
        Ok(Box::new(Whisper {
            state,
            is_small: bytes.len() < SMALL,
        }))
    }

    /// The model, and the room it calculates in. The room is kept because
    /// making it takes time.
    struct Whisper {
        state: WhisperState,
        /// It is the smallest model.
        is_small: bool,
    }

    impl Engine for Whisper {
        fn hear(
            &mut self,
            sound: &[f32],
            language: Option<&str>,
            stop: &AtomicBool,
        ) -> Result<String, WhisperError> {
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            params.set_n_threads(threads());
            params.set_language(language);
            params.set_translate(false);
            // What was said before does not belong to this.
            params.set_no_context(true);
            params.set_no_timestamps(true);
            let seconds = sound.len().div_ceil(RATE);
            params.set_audio_ctx(steps(seconds, self.is_small) as c_int);
            // Otherwise it tries noise up to six times, each time with more fantasy.
            params.set_temperature_inc(0.0);
            // Nobody says more than this. In noise it may repeat itself without end.
            params.set_max_tokens((24 + 20 * seconds) as c_int);
            // No descriptions of sounds.
            params.set_suppress_nst(true);
            // What someone says is not printed anywhere.
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            watch(&mut params, stop);
            let heard = self.state.full(params, sound);
            if stop.load(Ordering::Relaxed) {
                // Ending early looks like a failure to whisper.cpp.
                return Err(WhisperError::Cancelled);
            }
            heard.map_err(broken)?;
            let mut text = String::new();
            for segment in self.state.as_iter() {
                text.push_str(&segment.to_str_lossy().map_err(broken)?);
            }
            Ok(text)
        }
    }

    /// Half of what the processor offers: two of them often share one core, and then the
    /// second one is no help.
    fn threads() -> c_int {
        let all = available_parallelism().map_or(MOST_THREADS, NonZero::get);
        (all / 2).clamp(all.min(4), MOST_THREADS) as c_int
    }

    /// How much of its 30 seconds the model looks at. The smallest one is fast enough with
    /// all of it, and says everything several times if there is less.
    fn steps(seconds: usize, is_small: bool) -> usize {
        if is_small {
            return STEPS;
        }
        let needed = seconds * STEPS_A_SECOND + MORE_STEPS;
        // The calculation is laid out in blocks of 64.
        needed.next_multiple_of(64).clamp(FEWEST_STEPS, STEPS)
    }

    /// Makes whisper.cpp look at `stop` between two steps of its calculation.
    ///
    /// The function of whisper-rs that takes a closure is not used: in version
    /// 0.16.0 it hands the closure back as another type than it was given.
    #[allow(unsafe_code)]
    fn watch(params: &mut FullParams<'_, '_>, stop: &AtomicBool) {
        unsafe extern "C" fn is_over(stop: *mut c_void) -> bool {
            // SAFETY: this is the address that is set below.
            let stop = unsafe { &*stop.cast::<AtomicBool>() };
            stop.load(Ordering::Relaxed)
        }
        // SAFETY: whisper.cpp calls this only while `full` runs, which takes
        // the parameters by value. `hear` borrows `stop` until after that. An
        // atomic flag may be read from any thread, and nothing is written.
        unsafe {
            params.set_abort_callback(Some(is_over));
            params.set_abort_callback_user_data(std::ptr::from_ref(stop).cast_mut().cast());
        }
    }

    fn broken(error: whisper_rs::WhisperError) -> WhisperError {
        tracing::error!(%error, "the speech engine failed");
        WhisperError::Broken
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn short_speech_is_little_work() {
            for (seconds, needed) in [(0, 512), (2, 512), (10, 640), (20, 1152), (30, 1500)] {
                assert_eq!(steps(seconds, false), needed, "{seconds}");
                assert_eq!(steps(seconds, true), STEPS);
            }
            assert!((1..=MOST_THREADS as c_int).contains(&threads()));
        }
    }
}

#[cfg(not(any(all(windows, target_arch = "x86_64"), target_os = "macos")))]
mod elsewhere {
    use super::{Engine, Language};
    use crate::WhisperError;

    /// Whether this computer can turn speech into text by itself.
    pub const fn check() -> Result<(), WhisperError> {
        Err(WhisperError::WrongSystem)
    }

    /// The languages the models know.
    #[must_use]
    pub const fn languages() -> Vec<Language> {
        Vec::new()
    }

    pub(crate) fn load(_: &[u8]) -> Result<Box<dyn Engine>, WhisperError> {
        Err(WhisperError::WrongSystem)
    }
}

#[cfg(all(test, any(all(windows, target_arch = "x86_64"), target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn languages_have_names() {
        let languages = languages();
        assert!(languages.len() > 90);
        for (code, name) in [("en", "English"), ("hi", "Hindi"), ("kn", "Kannada")] {
            assert!(
                languages
                    .iter()
                    .any(|language| language.code == code && language.name == name),
                "{name}"
            );
        }
        assert!(languages.is_sorted_by(|a, b| a.name < b.name));
    }

    #[test]
    fn a_file_that_is_no_model_is_refused() {
        // Without the processor for it, the reason is another one.
        if check().is_ok() {
            assert_eq!(load(b"not a model").err(), Some(WhisperError::Broken));
        }
    }
}
