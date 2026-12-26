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

use std::{
    fmt::{self, Write},
    path::Path,
    sync::Arc,
};

use sky_voice::Spotter;

use crate::{dictionary::Dictionary, engine::Engine, name::Phrase};
pub use error::WakeError;

/// How easily a word counts as heard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ear {
    /// Only if it is said clearly. Hardly anything else is ever taken for it.
    Strict,
    #[default]
    Normal,
    /// Also if somebody says it in a way of their own. That finds more people, and more that
    /// is something else.
    Keen,
}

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
        ear: Ear,
    ) -> Result<Box<dyn Spotter>, WakeError> {
        let phrases = words
            .iter()
            .map(|word| name::phrase(word, &self.dictionary))
            .collect::<Result<Vec<_>, _>>()?;
        if phrases.is_empty() {
            return Err(WakeError::Empty);
        }
        Ok(Engine::listen(&self.engine, keywords(&phrases, ear)))
    }
}

/// How sure the model has to be of the sounds of a word, on average, from 0 to 1. A single
/// word also comes up in the middle of a sentence, which "Hey Jarvis" does not.
const SURE: f32 = 0.15;
const SURE_OF_ONE_WORD: f32 = 0.4;

/// How much worse than its best guess a word may fit, for each of its sounds, and still
/// count as heard: 0.7 is half as likely. With more, a name is found more often, and more
/// that is something else is taken for it. Less sounds like a long name by chance.
fn leeway(sounds: usize, ear: Ear) -> f32 {
    let more = match ear {
        Ear::Strict => -0.15,
        Ear::Normal => 0.0,
        Ear::Keen => 0.2,
    };
    more + (0.2 + 0.05 * sounds as f32).clamp(0.5, 0.7)
}

/// What the model listens for: a line for each way to say a word. Behind its sounds stand
/// the leeway after `:`, how sure the model has to be after `#`, and after `@` the place of
/// the word in the list.
fn keywords(phrases: &[Phrase], ear: Ear) -> String {
    let mut lines = String::new();
    for (place, Phrase { words, ways }) in phrases.iter().enumerate() {
        let leeway = leeway(ways.first().map_or(0, |way| way.sounds.len()), ear);
        let sure = if *words == 1 { SURE_OF_ONE_WORD } else { SURE };
        for way in ways {
            let sounds = way.sounds.join(" ");
            // Writing into a text cannot fail.
            let _ = writeln!(lines, "{sounds} :{leeway:.2} #{sure} @{place}");
        }
    }
    lines
}

/// The dictionary would be three megabytes.
impl fmt::Debug for Wake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Wake").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// The files that come with the app.
    pub(crate) fn model() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/model"))
    }

    pub(crate) fn dictionary() -> Dictionary {
        let text = files::read(&model(), files::DICTIONARY).unwrap();
        Dictionary::new(String::from_utf8(text).unwrap())
    }

    #[test]
    fn the_model_is_told_every_way_to_say_a_word() {
        let dictionary = dictionary();
        let words = ["Hey Jarvis", "stop", "ಹೇ ಗಣೇಶ್"];
        let phrases = words.map(|word| name::phrase(word, &dictionary).unwrap());
        let lines = keywords(&phrases, Ear::Normal);
        let first = lines.lines().next();
        assert_eq!(first, Some("HH EY1 JH AA1 R V AH0 S :0.60 #0.15 @0"));
        assert!(lines.contains("\nS T AA1 P :0.50 #0.4 @1\n"), "{lines}");
        assert!(lines.contains("\nHH EY1 G AH0 N EY1 SH :0.55 #0.15 @2\n"));

        let tokens = files::read(&model(), files::TOKENS).unwrap();
        let tokens = String::from_utf8(tokens).unwrap();
        let tokens: Vec<&str> = tokens
            .lines()
            .filter_map(|line| line.split(' ').next())
            .collect();
        for line in lines.lines() {
            let (sounds, _) = line.split_once(" :").unwrap();
            // sherpa-onnx takes none of the words if it does not know one of the sounds.
            for sound in sounds.split(' ') {
                assert!(tokens.contains(&sound), "{sound:?} in {line}");
            }
        }
        for (place, word) in words.iter().enumerate() {
            let ways = lines.matches(&format!("@{place}\n")).count();
            assert!((40..=256).contains(&ways), "{ways} ways for {word}");
        }
    }

    #[test]
    fn long_names_have_more_leeway() {
        for (sounds, much) in [(0, 0.5), (4, 0.5), (6, 0.5), (8, 0.6), (10, 0.7), (30, 0.7)] {
            assert!(
                (leeway(sounds, Ear::Normal) - much).abs() < 1e-6,
                "{sounds}"
            );
            assert!(leeway(sounds, Ear::Strict) < much && leeway(sounds, Ear::Keen) > much);
        }
    }
}
