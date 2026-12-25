//! The models on this computer, and the one that is in memory.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use tokio::{task::spawn_blocking, time::sleep};

use crate::{
    WhisperError,
    catalog::{MODELS, Model, SOURCE},
    download::Running,
    engine::{self, Engine},
};

/// How long Sky-Dev waits. The tests are less patient.
#[derive(Clone, Copy)]
pub(crate) struct Pace {
    /// A model needs a lot of memory. When nobody has spoken for this long, it
    /// is freed.
    pub idle: Duration,
    /// Before a download that broke off is tried again.
    pub retry: Duration,
}

const PACE: Pace = Pace {
    idle: Duration::from_secs(10 * 60),
    retry: Duration::from_secs(1),
};

/// Makes an engine from the content of a model's file.
type Load = fn(&[u8]) -> Result<Box<dyn Engine>, WhisperError>;

/// The speech models that were downloaded, and turning speech into text with
/// them.
pub struct Whisper {
    pub(crate) folder: PathBuf,
    /// Where the files are downloaded from.
    pub(crate) source: String,
    models: &'static [Model],
    load: Load,
    pub(crate) pace: Pace,
    /// Held while a model works, so that two never do at the same time.
    loaded: Mutex<Option<Loaded>>,
    /// Something waits for the time to free the memory.
    watched: AtomicBool,
    pub(crate) running: Mutex<Option<Running>>,
}

struct Loaded {
    model: &'static str,
    engine: Box<dyn Engine>,
    used: Instant,
}

impl Whisper {
    /// `folder` is where the models are kept. It does not have to exist.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self::with(folder, SOURCE.to_owned(), &MODELS, engine::load, PACE)
    }

    pub(crate) fn with(
        folder: PathBuf,
        source: String,
        models: &'static [Model],
        load: Load,
        pace: Pace,
    ) -> Self {
        Self {
            folder,
            source,
            models,
            load,
            pace,
            loaded: Mutex::new(None),
            watched: AtomicBool::new(false),
            running: Mutex::new(None),
        }
    }

    /// The models there are, whether they were downloaded or not.
    #[must_use]
    pub const fn models(&self) -> &'static [Model] {
        self.models
    }

    #[must_use]
    pub fn find(&self, id: &str) -> Option<&'static Model> {
        self.models.iter().find(|model| model.id == id)
    }

    /// Whether the file is there and complete. What is in it is checked each
    /// time it is loaded.
    #[must_use]
    pub fn has(&self, model: &Model) -> bool {
        fs::metadata(self.path(model)).is_ok_and(|file| file.is_file() && file.len() == model.bytes)
    }

    /// How many bytes are there of a download that was not completed. The next
    /// one goes on from there.
    #[must_use]
    pub fn kept(&self, model: &Model) -> u64 {
        fs::metadata(self.part(model)).map_or(0, |file| file.len())
    }

    /// Deletes a model, and what is there of a download that was not
    /// completed. This may have to wait until the model is done with a
    /// sentence, so call it where that does not matter.
    pub fn remove(&self, model: &Model) -> Result<(), WhisperError> {
        let mut loaded = lock(&self.loaded);
        if loaded
            .as_ref()
            .is_some_and(|loaded| loaded.model == model.id)
        {
            *loaded = None;
        }
        delete(&self.path(model))?;
        delete(&self.part(model))
    }

    pub(crate) fn path(&self, model: &Model) -> PathBuf {
        self.folder.join(model.file)
    }

    /// Where a file is until all of it is there and was checked.
    pub(crate) fn part(&self, model: &Model) -> PathBuf {
        self.folder.join(format!("{}.part", model.file))
    }

    /// Writes down what is said in `sound`. The first time it loads the model,
    /// which takes a moment.
    pub(crate) fn hear(
        &self,
        model: &'static Model,
        sound: &[f32],
        language: Option<&str>,
        stop: &AtomicBool,
    ) -> Result<String, WhisperError> {
        let mut loaded = lock(&self.loaded);
        if stop.load(Ordering::Relaxed) {
            return Err(WhisperError::Cancelled);
        }
        let mut current = self.current(&mut loaded, model)?;
        let heard = current.engine.hear(sound, language, stop);
        current.used = Instant::now();
        // After a failure the next try starts afresh.
        if !matches!(heard, Err(WhisperError::Broken)) {
            *loaded = Some(current);
        }
        heard
    }

    /// Loads the model if it is not in memory yet.
    pub(crate) fn prepare(&self, model: &'static Model) -> Result<(), WhisperError> {
        let mut loaded = lock(&self.loaded);
        let current = self.current(&mut loaded, model)?;
        *loaded = Some(current);
        Ok(())
    }

    /// Takes the model out of `loaded`, or loads it.
    fn current(
        &self,
        loaded: &mut Option<Loaded>,
        model: &'static Model,
    ) -> Result<Loaded, WhisperError> {
        match loaded.take() {
            Some(current) if current.model == model.id => Ok(current),
            other => {
                // Two models may not fit into the memory.
                drop(other);
                self.load(model)
            }
        }
    }

    fn load(&self, model: &'static Model) -> Result<Loaded, WhisperError> {
        let started = Instant::now();
        let bytes = self.read(model)?;
        let engine = (self.load)(&bytes)?;
        tracing::info!(
            model = model.id,
            ms = started.elapsed().as_millis() as u64,
            "speech model loaded"
        );
        Ok(Loaded {
            model: model.id,
            engine,
            used: Instant::now(),
        })
    }

    /// The content of a model's file. It is checked every time, because the
    /// engine trusts what is in it.
    fn read(&self, model: &Model) -> Result<Vec<u8>, WhisperError> {
        let path = self.path(model);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(WhisperError::NotDownloaded);
            }
            Err(error) => return Err(WhisperError::disk(&error)),
        };
        if hex(&Sha256::digest(&bytes)) == model.sha256 {
            Ok(bytes)
        } else {
            tracing::warn!(model = model.id, "the speech model is damaged");
            delete(&path)?;
            Err(WhisperError::Damaged)
        }
    }

    /// Frees the memory once nobody has spoken for a while. Has to be called
    /// after a model was used, from a thread of the async runtime.
    pub(crate) fn watch(self: &Arc<Self>) {
        if self.watched.swap(true, Ordering::AcqRel) {
            return;
        }
        let whisper = Arc::downgrade(self);
        let pause = self.pace.idle / 4;
        tokio::spawn(async move {
            loop {
                sleep(pause).await;
                let Some(whisper) = whisper.upgrade() else {
                    return;
                };
                // The model may be in the middle of a sentence.
                match spawn_blocking(move || whisper.free_if_idle()).await {
                    Ok(false) => {}
                    Ok(true) | Err(_) => return,
                }
            }
        });
    }

    /// Returns whether there is nothing left to wait for.
    fn free_if_idle(&self) -> bool {
        let mut loaded = lock(&self.loaded);
        if loaded
            .as_ref()
            .is_some_and(|loaded| loaded.used.elapsed() < self.pace.idle)
        {
            return false;
        }
        if let Some(loaded) = loaded.take() {
            tracing::info!(model = loaded.model, "speech model freed");
        }
        // While the lock is held, so that the next sentence starts a new
        // watch if it comes after this.
        self.watched.store(false, Ordering::Release);
        true
    }

    #[cfg(test)]
    pub(crate) fn is_loaded(&self) -> bool {
        lock(&self.loaded).is_some()
    }
}

/// Nothing here is left half done when a thread panics, so its lock can still
/// be used.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A file that is not there is as good as deleted.
pub(crate) fn delete(path: &Path) -> Result<(), WhisperError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(WhisperError::disk(&error)),
        _ => Ok(()),
    }
}

/// The way checksums are usually written.
pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|digit| char::from(DIGITS[usize::from(digit)]))
        .collect()
}
