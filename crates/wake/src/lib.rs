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
mod person;
mod sounds;

use std::{
    fmt::{self, Write},
    path::Path,
    sync::Arc,
};

use sky_voice::Spotter;

use crate::{dictionary::Dictionary, engine::Engine, name::Phrase};
pub use error::WakeError;
pub use person::{People, Voiceprint};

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

/// How strictly the model compares what it hears with one of the words.
#[derive(Debug, PartialEq)]
struct Care {
    /// How many of the ways to say it count.
    ways: usize,
    /// How much worse than the model's best guess it may fit, for each of its sounds, and
    /// still count as heard: 0.7 is half as likely, and 1.7 a fifth.
    leeway: f32,
    /// How sure the model has to be of its sounds, on average, from 0 to 1.
    sure: f32,
}

impl Care {
    /// A single word was measured with 16 names, in more than three hours of lectures and
    /// sentences read in English, Hindi and Kannada in which nobody said them, and with
    /// synthetic voices that did. It is in the middle of other sentences, so it has to be
    /// clear.
    ///
    /// "Hey" and a name is said in many ways, so it has more leeway. Measured with 60
    /// synthetic voices, most of them with the accents of other languages, and with 3.1 hours
    /// of speech in Kannada, Hindi and English in which nobody said it, for "Hey Jarvis":
    ///
    /// | leeway, sure | found | wrong in an hour of speech | after a pause |
    /// |---|---|---|---|
    /// | 3.4, 0.05 | 85 % | 110 to 140 | not measured |
    /// | 2.9, 0.05 | 83 % | about 50 | about 14 |
    /// | 2.4, 0.1 | 72 % | 15 to 29 | 3 to 7 |
    /// | 2.0, 0.1 | 61 % | 5 to 10 | 1 to 5 |
    /// | 1.4, 0.15 | 52 % | 0 to 3 | less than 1 |
    ///
    /// Version 0.15 had the first two. That opened Sky-Dev all the time. Whoever uses this
    /// has to look whether there was a pause before the word, and otherwise ask again with
    /// [`Ear::Strict`].
    fn for_word(phrase: &Phrase, ear: Ear) -> Self {
        // Less sounds like a long name by chance.
        let sounds = phrase.ways.first().map_or(0, |way| way.sounds.len());
        let leeway = (0.2 + 0.05 * sounds as f32).clamp(0.5, 0.7);
        if phrase.words > 1 {
            let (more, sure) = match ear {
                Ear::Strict => (1.4, 0.15),
                Ear::Normal => (2.0, 0.1),
                Ear::Keen => (2.4, 0.1),
            };
            return Self {
                ways: phrase.ways.len(),
                leeway: leeway * more,
                sure,
            };
        }
        let (ways, more, sure) = match ear {
            Ear::Strict => (16, -0.1, 0.5),
            Ear::Normal => (16, 0.0, 0.5),
            Ear::Keen => (64, 0.15, 0.4),
        };
        Self {
            ways,
            leeway: leeway + more,
            sure,
        }
    }
}

/// What the model listens for: a line for each way to say a word. Behind its sounds stand
/// the leeway after `:`, how sure the model has to be after `#`, and after `@` the place of
/// the word in the list.
fn keywords(phrases: &[Phrase], ear: Ear) -> String {
    let mut lines = String::new();
    for (place, phrase) in phrases.iter().enumerate() {
        let Care { ways, leeway, sure } = Care::for_word(phrase, ear);
        for way in phrase.ways.iter().take(ways) {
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
        assert_eq!(first, Some("HH EY1 JH AA1 R V AH0 S :1.20 #0.1 @0"));
        assert!(lines.contains("\nS T AA1 P :0.50 #0.5 @1\n"), "{lines}");
        assert!(lines.contains("\nHH EY1 G AH0 N EY1 SH :1."));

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
            assert!((16..=256).contains(&ways), "{ways} ways for {word}");
        }
    }

    #[test]
    fn long_names_and_keen_ears_have_more_leeway() {
        let care = |name: &str, ear| {
            let phrase = name::phrase(name, &dictionary()).unwrap();
            Care::for_word(&phrase, ear)
        };
        let normal = |name: &str| care(name, Ear::Normal);
        assert!(normal("Hey Raju").leeway < normal("Hey Jarvis").leeway);
        assert!(normal("Hey Jarvis").leeway < normal("Good morning Computer").leeway);
        for name in ["Hey Jarvis", "Nexus"] {
            let (strict, keen) = (care(name, Ear::Strict), care(name, Ear::Keen));
            let normal = normal(name);
            assert!(strict.leeway < normal.leeway && normal.leeway < keen.leeway);
            assert!(keen.sure <= normal.sure && normal.sure <= strict.sure);
        }
        // A single word comes up in the middle of other sentences.
        let (single, phrase) = (normal("Nexus"), normal("Hey Nexus"));
        assert!(single.sure > phrase.sure && single.ways < phrase.ways);
    }
}
