//! Saying things aloud: what is read out of a text, and the system's own
//! voice as a [`Speaker`].

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use sky_platform::Platform;
use sky_providers::{CancellationToken, ProviderError, Speaker};

use crate::Language;

/// More than this is tiring to listen to.
const MOST_SPOKEN: usize = 400;
/// A sentence that ends before this is too little to stop at.
const LEAST_SPOKEN: usize = MOST_SPOKEN / 3;
/// Marks that mean something to the eye only.
const MARKS: [char; 5] = ['*', '`', '#', '~', '|'];
/// What a sentence ends with, when a space or nothing follows it.
const ENDS: [char; 5] = ['.', '!', '?', '।', '。'];

/// What is read out of a text that was written for the screen: no marks that
/// mean nothing to the ear, no web addresses, and only the first few
/// sentences. A text in another language than the chosen one stays on the screen, and
/// that is said instead. `None` if there is nothing to say.
#[must_use]
pub fn aloud(text: &str, language: Language) -> Option<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .filter_map(|word| word_aloud(word, language))
        .collect();
    if words.is_empty() {
        return None;
    }
    let text = words.join(" ");
    if !language.fits(&text) {
        return Some(language.it_is_on_the_screen().to_owned());
    }
    let Some((cut, _)) = text.char_indices().nth(MOST_SPOKEN) else {
        return Some(text);
    };
    let start = &text[..cut];
    let ends_sentence = |&(at, letter): &(usize, char)| {
        let next = text[at + letter.len_utf8()..].chars().next();
        ENDS.contains(&letter) && next.is_none_or(char::is_whitespace)
    };
    let sentences = start
        .char_indices()
        .skip(LEAST_SPOKEN)
        .filter(ends_sentence)
        .last()
        .map(|(at, letter)| start[..at + letter.len_utf8()].to_owned());
    let spoken = sentences.unwrap_or_else(|| {
        // One long sentence. It ends between two words.
        let words = start.rfind(' ').map_or(start, |end| &start[..end]);
        let words = words.trim_end_matches([',', ';', ':']);
        if words.ends_with(ENDS) {
            words.to_owned()
        } else {
            format!("{words}.")
        }
    });
    Some(format!("{spoken} {}", language.the_rest()))
}

/// One word as it is said. `None` if it was only a mark.
fn word_aloud(word: &str, language: Language) -> Option<String> {
    if word.contains("://") {
        // An address is spelled out letter by letter, which helps nobody.
        let mut said = language.a_link().to_owned();
        said.extend(
            word.chars()
                .next_back()
                .filter(|last| ".,;:!?".contains(*last)),
        );
        return Some(said);
    }
    let said: String = word
        .chars()
        .filter(|letter| !MARKS.contains(letter) && !letter.is_control())
        .map(|letter| if letter == '_' { ' ' } else { letter })
        .collect();
    let said = said.trim();
    (!said.is_empty()).then(|| said.to_owned())
}

/// The voice that comes with the system. Nothing leaves the computer.
pub struct SystemSpeaker {
    platform: Arc<Platform>,
    language: Language,
}

impl SystemSpeaker {
    #[must_use]
    pub const fn new(platform: Arc<Platform>, language: Language) -> Self {
        Self { platform, language }
    }
}

/// Ends the work of the voice when nobody waits for it any more.
struct Hush(Arc<AtomicBool>);

impl Drop for Hush {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[async_trait::async_trait]
impl Speaker for SystemSpeaker {
    async fn speak(
        &self,
        text: &str,
        on_sound: &mut (dyn FnMut(Vec<i16>) + Send),
        cancel: &CancellationToken,
    ) -> sky_providers::Result<()> {
        let stop = Arc::new(AtomicBool::new(false));
        let _hush = Hush(Arc::clone(&stop));
        let (platform, text) = (Arc::clone(&self.platform), text.to_owned());
        let (language, stop) = (self.language.code(), Arc::clone(&stop));
        let made = tokio::task::spawn_blocking(move || {
            // All of it at once: the system does not take long for a sentence.
            platform.speech.voice(&text, language, &stop)
        });
        match cancel.run_until_cancelled(made).await {
            None => Err(ProviderError::Cancelled),
            Some(Ok(Ok(sound))) => {
                on_sound(sound);
                Ok(())
            }
            Some(Ok(Err(error))) => Err(ProviderError::NoVoice(error.to_string())),
            Some(Err(error)) => {
                tracing::error!(%error, "speaking was interrupted");
                Err(ProviderError::Interrupted)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THE_REST: &str = Language::English.the_rest();

    fn aloud(text: &str) -> Option<String> {
        super::aloud(text, Language::English)
    }

    #[test]
    fn a_short_answer_is_read_out_whole() {
        assert_eq!(
            aloud("The note is saved."),
            Some("The note is saved.".to_owned())
        );
        assert_eq!(
            aloud("  Two lines\n\nbecome   one.  "),
            Some("Two lines become one.".to_owned())
        );
    }

    #[test]
    fn marks_for_the_eye_are_left_out() {
        for (written, said) in [
            ("**Done.** I saved `notes.txt`.", "Done. I saved notes.txt."),
            ("## Result\n* one\n* two", "Result one two"),
            (
                "See https://example.com/a?b=c for more.",
                "See a link for more.",
            ),
            ("It is at https://example.com.", "It is at a link."),
            ("the file_name was kept", "the file name was kept"),
            ("a\u{0}b\u{7}c", "abc"),
        ] {
            assert_eq!(aloud(written).as_deref(), Some(said), "{written}");
        }
    }

    #[test]
    fn nothing_is_said_when_there_are_no_words() {
        for written in ["", "   \n ", "***", "` `"] {
            assert_eq!(aloud(written), None, "{written:?}");
        }
    }

    #[test]
    fn a_long_answer_stops_after_a_sentence() {
        let sentence = "This sentence has exactly fifty characters in it. ";
        assert_eq!(sentence.len(), 50);
        let said = aloud(&sentence.repeat(20)).unwrap();
        // Eight sentences fit in 400 characters.
        assert_eq!(
            said,
            format!("{} {THE_REST}", sentence.repeat(8).trim_end())
        );
    }

    #[test]
    fn a_first_sentence_that_is_too_short_is_not_all_that_is_said() {
        let said = aloud(&format!("Done. {}", "word ".repeat(200))).unwrap();
        assert!(said.starts_with("Done. word word"), "{said}");
        assert!(said.ends_with(&format!("word. {THE_REST}")), "{said}");
        assert!(said.chars().count() <= MOST_SPOKEN + 1 + THE_REST.len());
    }

    #[test]
    fn one_endless_sentence_stops_between_words() {
        let said = aloud(&"word, ".repeat(200)).unwrap();
        assert!(said.ends_with(&format!("word. {THE_REST}")), "{said}");
        assert!(said.chars().count() <= MOST_SPOKEN + 1 + THE_REST.len());
        // A word without an end is cut where the limit is.
        let said = aloud(&"a".repeat(1000)).unwrap();
        assert_eq!(said, format!("{}. {THE_REST}", "a".repeat(MOST_SPOKEN)));
    }

    #[test]
    fn letters_of_several_bytes_are_not_cut_in_half() {
        let said = aloud(&"ä".repeat(1000)).unwrap();
        assert!(said.starts_with(&"ä".repeat(MOST_SPOKEN)));
        // Hindi ends a sentence with its own mark.
        for (language, sentence) in [
            (Language::Hindi, "यह एक वाक्य है।"),
            (Language::Kannada, "ಇದು ಒಂದು ವಾಕ್ಯ."),
        ] {
            let said = super::aloud(&format!("{sentence} ").repeat(100), language).unwrap();
            let end = format!("{sentence} {}", language.the_rest());
            assert!(said.ends_with(&end), "{said}");
        }
    }

    #[test]
    fn another_language_stays_on_the_screen() {
        for (text, language) in [
            ("The server did not answer.", Language::Hindi),
            ("The server did not answer.", Language::Kannada),
            ("यह नहीं हुआ।", Language::English),
            ("日本語。", Language::English),
        ] {
            let said = super::aloud(text, language);
            assert_eq!(
                said.as_deref(),
                Some(language.it_is_on_the_screen()),
                "{text}"
            );
        }
    }

    #[test]
    fn what_ends_a_sentence_already_gets_no_second_point() {
        // The only sentence end comes too early to stop at.
        let text = format!("{} Done. {}", "a ".repeat(60), "b".repeat(500));
        let said = aloud(&text).unwrap();
        assert!(said.ends_with(&format!("a Done. {THE_REST}")), "{said}");
    }

    #[test]
    fn a_number_with_a_point_does_not_end_a_sentence() {
        let text = format!(
            "{} It costs 3.50 in all. {}",
            "a ".repeat(180),
            "b ".repeat(100)
        );
        let said = aloud(&text).unwrap();
        assert!(said.contains("3.50 in all."), "{said}");
        assert!(!said.contains(" b"), "{said}");
    }
}
