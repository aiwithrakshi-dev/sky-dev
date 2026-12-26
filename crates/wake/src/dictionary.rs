//! How English words are said, from the pronouncing dictionary that the model
//! was taught with.

use crate::sounds::{self, Sound};

/// The text of `en.phone`: a word in capital letters on every line, and then
/// its sounds.
pub(crate) struct Dictionary(String);

impl Dictionary {
    pub(crate) fn new(text: String) -> Self {
        Self(text)
    }

    /// The sounds of a word in small letters.
    ///
    /// Reads all of it, which takes a few milliseconds. That happens once for a
    /// new name, and spares an index in memory all day.
    pub(crate) fn find(&self, word: &str) -> Option<Vec<Sound>> {
        let sounds = self.0.lines().find_map(|line| {
            let (written, sounds) = line.split_once(' ')?;
            written.eq_ignore_ascii_case(word).then_some(sounds)
        })?;
        sounds.split_whitespace().map(sounds::find).collect()
    }
}
