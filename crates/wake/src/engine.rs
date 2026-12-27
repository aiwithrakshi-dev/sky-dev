//! What runs the model. On the systems Sky-Dev is made for that is sherpa-onnx,
//! on the processor.

#[cfg(any(
    all(windows, any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos"
))]
pub(crate) use here::{Engine, VoiceEngine};

#[cfg(not(any(
    all(windows, any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos"
)))]
pub(crate) use elsewhere::{Engine, VoiceEngine};

#[cfg(any(
    all(windows, any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos"
))]
mod here {
    use std::{path::Path, sync::Arc};

    use sherpa_onnx::{
        KeywordSpotter, KeywordSpotterConfig, OnlineModelConfig, OnlineStream,
        OnlineTransducerModelConfig, SpeakerEmbeddingExtractor, SpeakerEmbeddingExtractorConfig,
    };
    use sky_voice::{RATE, Spotted, Spotter};

    use crate::{
        WakeError,
        clock::Clock,
        files::{DECODER, ENCODER, JOINER, SPEAKER},
    };

    /// How many guesses about what it hears are followed at the same time. With the 4
    /// that sherpa-onnx takes otherwise, a name is often dropped before it is complete:
    /// of 16 names in voices from India, one in five was found, and with 64 nearly all.
    const GUESSES: i32 = 64;

    /// The model in memory. It keeps nothing about what it hears, so that any
    /// number of [`Listener`]s can use it at the same time.
    pub(crate) struct Engine(KeywordSpotter);

    impl Engine {
        /// Reads the model. The files have to be the right ones: sherpa-onnx ends
        /// the whole program over some that are not.
        pub(crate) fn load(folder: &Path, tokens: Vec<u8>) -> Result<Self, WakeError> {
            let path = |name: &str| {
                let path = folder.join(name).to_str().map(str::to_owned);
                path.ok_or(WakeError::Files).map(Some)
            };
            let config = KeywordSpotterConfig {
                model_config: OnlineModelConfig {
                    transducer: OnlineTransducerModelConfig {
                        encoder: path(ENCODER)?,
                        decoder: path(DECODER)?,
                        joiner: path(JOINER)?,
                    },
                    // Otherwise it reads the model twice to find that out.
                    model_type: Some("zipformer2".to_owned()),
                    tokens_buf: Some(tokens),
                    num_threads: 1,
                    ..OnlineModelConfig::default()
                },
                max_active_paths: GUESSES,
                // Every stream brings its own words. It wants some here as well,
                // and takes an empty line for none.
                keywords_buf: Some("\n".to_owned()),
                ..KeywordSpotterConfig::default()
            };
            KeywordSpotter::create(&config)
                .map(Self)
                .ok_or(WakeError::Broken)
        }

        /// Listens for `keywords`: a line for each way to say a word, with its
        /// sounds, and `@` before the place of the word in the list.
        pub(crate) fn listen(engine: &Arc<Self>, keywords: String) -> Box<dyn Spotter> {
            Box::new(Listener {
                stream: engine.0.create_stream_with_keywords(&keywords),
                engine: Arc::clone(engine),
                keywords,
                clock: Clock::default(),
            })
        }
    }

    /// The model that tells voices apart. It keeps nothing about what it hears.
    pub(crate) struct VoiceEngine(SpeakerEmbeddingExtractor);

    impl VoiceEngine {
        pub(crate) fn load(folder: &Path) -> Result<Self, WakeError> {
            let model = folder.join(SPEAKER).to_str().map(str::to_owned);
            let config = SpeakerEmbeddingExtractorConfig {
                model: Some(model.ok_or(WakeError::Files)?),
                ..SpeakerEmbeddingExtractorConfig::default()
            };
            SpeakerEmbeddingExtractor::create(&config)
                .map(Self)
                .ok_or(WakeError::Broken)
        }

        pub(crate) fn numbers(&self, sound: &[f32]) -> Option<Vec<f32>> {
            let stream = self.0.create_stream()?;
            stream.accept_waveform(RATE as i32, sound);
            stream.input_finished();
            if self.0.is_ready(&stream) {
                self.0.compute(&stream)
            } else {
                None
            }
        }
    }

    struct Listener {
        engine: Arc<Engine>,
        keywords: String,
        /// The sound that was heard, and how far the model is in it.
        stream: OnlineStream,
        clock: Clock,
    }

    impl Spotter for Listener {
        fn hear(&mut self, sound: &[f32]) -> Option<Spotted> {
            let model = &self.engine.0;
            if !sound.is_empty() {
                self.stream.accept_waveform(RATE as i32, sound);
                self.clock.hear(sound.len());
            }
            while model.is_ready(&self.stream) {
                model.decode(&self.stream);
                self.clock.step();
                let Some(result) = model.get_result(&self.stream) else {
                    continue;
                };
                let (Ok(word), Some(last)) = (result.keyword.parse(), result.timestamps.last())
                else {
                    // Nearly always: none of the words.
                    continue;
                };
                let since = self.clock.since(*last);
                model.reset(&self.stream);
                self.clock.begin_again();
                return Some(Spotted { word, since });
            }
            None
        }

        fn reset(&mut self) {
            // A new one, because the old one still has sound that the model did
            // not get to.
            self.stream = self.engine.0.create_stream_with_keywords(&self.keywords);
            self.clock = Clock::default();
        }
    }
}

#[cfg(not(any(
    all(windows, any(target_arch = "x86_64", target_arch = "aarch64")),
    target_os = "macos"
)))]
mod elsewhere {
    use std::{path::Path, sync::Arc};

    use sky_voice::Spotter;

    use crate::WakeError;

    /// There is none.
    pub(crate) enum Engine {}
    /// Nor this one.
    pub(crate) enum VoiceEngine {}

    impl VoiceEngine {
        pub(crate) fn load(_: &Path) -> Result<Self, WakeError> {
            Err(WakeError::WrongSystem)
        }

        pub(crate) fn numbers(&self, _: &[f32]) -> Option<Vec<f32>> {
            match *self {}
        }
    }

    impl Engine {
        pub(crate) fn load(_: &Path, _: Vec<u8>) -> Result<Self, WakeError> {
            Err(WakeError::WrongSystem)
        }

        pub(crate) fn listen(engine: &Arc<Self>, _: String) -> Box<dyn Spotter> {
            match **engine {}
        }
    }
}
