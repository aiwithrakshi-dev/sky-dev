use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use sky_providers::{
    CancellationToken, ProviderError, Result, Timing, Transcriber, Transcript, Usage,
};

use crate::{Whisper, WhisperError, sound, text};

/// Turns speech into text on this computer, with one of the models that were
/// downloaded.
pub struct LocalTranscriber {
    whisper: Arc<Whisper>,
    /// `None` if the model has to find it out, which takes it twice as long.
    language: Option<String>,
}

impl LocalTranscriber {
    /// `language` is one of the codes in [`languages`](crate::languages).
    #[must_use]
    pub const fn new(whisper: Arc<Whisper>, language: Option<String>) -> Self {
        Self { whisper, language }
    }

    /// Loads a model, so that the first sentence does not have to wait for it.
    pub async fn prepare(&self, model: &str) -> std::result::Result<(), WhisperError> {
        let model = self
            .whisper
            .find(model)
            .ok_or(WhisperError::NotDownloaded)?;
        let whisper = Arc::clone(&self.whisper);
        let ready = tokio::task::spawn_blocking(move || {
            let ready = whisper.prepare(model);
            whisper.watch();
            ready
        });
        ready.await.map_err(|error| {
            tracing::error!(%error, "loading the speech model was interrupted");
            WhisperError::Broken
        })?
    }
}

/// Ends the calculation when nobody waits for the text any more.
struct End(Arc<AtomicBool>);

impl Drop for End {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[async_trait::async_trait]
impl Transcriber for LocalTranscriber {
    async fn transcribe(
        &self,
        model: &str,
        wav: &[u8],
        cancel: &CancellationToken,
    ) -> Result<Transcript> {
        let started = Instant::now();
        let model = self
            .whisper
            .find(model)
            .ok_or(WhisperError::NotDownloaded)?;
        let sound = sound::samples(wav).ok_or_else(|| {
            tracing::error!("the speech engine was given a sound it cannot read");
            WhisperError::Broken
        })?;

        let stop = Arc::new(AtomicBool::new(false));
        let _end = End(Arc::clone(&stop));
        let (whisper, language) = (Arc::clone(&self.whisper), self.language.clone());
        let work = tokio::task::spawn_blocking(move || {
            let heard = whisper.hear(model, &sound, language.as_deref(), &stop);
            // Here, because nobody may be waiting for the text any more. The
            // model is in memory all the same.
            whisper.watch();
            heard
        });
        let heard = tokio::select! {
            heard = work => heard.map_err(|error| {
                tracing::error!(%error, "turning speech into text was interrupted");
                WhisperError::Broken
            })?,
            // The calculation ends by itself within a moment.
            () = cancel.cancelled() => return Err(ProviderError::Cancelled),
        };
        let took = started.elapsed();
        Ok(Transcript {
            text: text::tidy(&heard?),
            // It costs nothing but the computer's time.
            usage: Usage::default(),
            timing: Timing {
                first: took,
                total: took,
            },
        })
    }
}
