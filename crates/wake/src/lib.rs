//! Hears its name, on this computer. No sound leaves it.
//!
//! A small model hears single sounds, and the user may type any name. So this
//! crate works out how a name sounds and lets the model listen for that. English
//! words come from a dictionary and other names from rules for their letters,
//! which may be Latin, Devanagari or Kannada.
//!
//! [`Wake`] is the model and the dictionary. [`Wake::listen_for`] makes a
//! [`Spotter`] for `sky_voice`.

mod clock;
mod dictionary;
mod engine;
mod error;
mod files;
mod indic;
mod latin;
mod name;
mod sounds;

use std::{fmt, path::Path, sync::Arc};

use sky_voice::Spotter;

use crate::{dictionary::Dictionary, engine::Engine, name::Phrase};
pub use error::WakeError;

/// The listener for names. Loading takes a moment, so it is kept and shared.
pub struct Wake {
    engine: Arc<Engine>,
    dictionary: Dictionary,
}

impl Wake {
    /// `folder` holds the files of `crates/wake/model`.
    pub fn load(folder: &Path) -> Result<Self, WakeError> {
        let dictionary = files::read(folder, files::DICTIONARY)?;
        let dictionary = String::from_utf8(dictionary).map_err(|_| WakeError::Files)?;
        for name in [files::ENCODER, files::DECODER, files::JOINER] {
            files::read(folder, name)?;
        }
        let engine = Engine::load(folder, files::read(folder, files::TOKENS)?)?;
        Ok(Self {
            engine: Arc::new(engine),
            dictionary: Dictionary::new(dictionary),
        })
    }

    /// Whether a name can be told from other speech. The error says in words for
    /// the user what to change. Needs no loaded model.
    pub fn check(name: &str) -> Result<(), WakeError> {
        name::check(name)
    }

    /// Listens for these words. The number in
    /// [`Spotted`](sky_voice::Spotted) is the place in this list. Each may be
    /// written in Latin letters, Devanagari or Kannada.
    ///
    /// Takes words that [`Self::check`] refuses as a name, because "stop" is a
    /// good word while Sky-Dev speaks. A word is told between 0.2 and 0.6
    /// seconds after it ends, so the [`Spotter`] has to get the quiet after it
    /// as well.
    pub fn listen_for(
        self: &Arc<Self>,
        words: &[String],
    ) -> Result<Box<dyn Spotter>, WakeError> {
        let phrases = words
            .iter()
            .map(|word| name::phrase(word, &self.dictionary))
            .collect::<Result<Vec<_>, _>>()?;
        if phrases.is_empty() {
            return Err(WakeError::Empty);
        }
        Ok(Engine::listen(&self.engine, keywords(&phrases)))
    }
}

/// The dictionary would be three megabytes.
impl fmt::Debug for Wake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Wake").finish_non_exhaustive()
    }
}
