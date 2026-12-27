//! Digits, the way people say them and speech-to-text writes them: as figures or as words, in
//! the letters of the language that it listens for. Many who speak Hindi or Kannada say them in
//! English.

/// The names of the digits from zero to nine. A word that is also something else is none of
/// them: "for" and "to" are in too many sentences.
const NAMES: [&[&str]; 10] = [
    &["zero", "ज़ीरो", "शून्य", "ಜೀರೋ", "ಶೂನ್ಯ", "ಸೊನ್ನೆ"],
    &["one", "एक", "वन", "ಒಂದು", "ಒನ್"],
    &["two", "टू", "दो", "ಎರಡು", "ಟೂ"],
    &["three", "तीन", "थ्री", "ತ್ರೀ", "ಮೂರು"],
    &["four", "चार", "फोर", "ನಾಲ್ಕು", "ಫೋರ್"],
    &["five", "पाँच", "पांच", "फाइव", "ಐದು", "ಫೈವ್"],
    &["six", "छः", "छह", "छै", "सिक्स", "ಆರು", "ಸಿಕ್ಸ್"],
    &["seven", "सात", "सेवन", "ಏಳು", "ಸೆವನ್", "ಸೆವೆನ್"],
    &["eight", "आठ", "एट", "ಎಂಟು", "ಎಯ್ಟ್", "ಏಟ್"],
    &["nine", "नाइन", "नौ", "ಒಂಬತ್ತು", "ನೈನ್"],
];

/// The digit that a word is the name of. Capital letters and marks do not matter.
#[must_use]
pub fn digit_named(word: &str) -> Option<u8> {
    let word = plain(word);
    let digit = NAMES
        .iter()
        .position(|names| names.iter().any(|name| plain(name) == word))?;
    u8::try_from(digit).ok()
}

/// The digits that are written as figures in a text, also "४" and "೪".
pub fn digits_in(text: &str) -> impl Iterator<Item = u8> {
    text.chars().filter_map(|letter| {
        let code = u32::from(letter);
        let digit = match code {
            0x30..=0x39 => code - 0x30,
            0x0966..=0x096f => code - 0x0966,
            0x0ce6..=0x0cef => code - 0x0ce6,
            _ => return None,
        };
        u8::try_from(digit).ok()
    })
}

/// Speech-to-text is not strict about the marks inside a word.
fn plain(word: &str) -> String {
    word.chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;

    #[test]
    fn every_digit_has_a_name_in_every_language() {
        for (digit, names) in (0..).zip(NAMES) {
            for language in Language::ALL {
                let has_one = names.iter().any(|name| language.fits(name));
                assert!(has_one, "{digit} in {language:?}");
            }
            for name in names {
                assert_eq!(digit_named(name), Some(digit), "{name}");
            }
        }
        for (word, digit) in [("Seven.", Some(7)), ("चार।", Some(4)), ("SIX", Some(6))] {
            assert_eq!(digit_named(word), digit, "{word}");
        }
        for word in ["", ".", "for", "to", "seventy", "7"] {
            assert_eq!(digit_named(word), None, "{word}");
        }
    }

    #[test]
    fn figures_are_read_in_every_script() {
        for text in ["47", "4 7", "४७", "೪, ೭.", "4a7"] {
            assert_eq!(digits_in(text).collect::<Vec<_>>(), [4, 7], "{text}");
        }
        assert_eq!(digits_in("four").count(), 0);
    }
}
