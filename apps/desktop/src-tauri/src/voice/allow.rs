//! A spoken yes. Anybody in the room, a video or Sky-Dev's own voice can say "yes". So
//! it only counts together with a number that is on the screen and is never read out:
//! whoever says that has seen the question. Pictures that go to a model do not have it,
//! because the card is in none of them.

use std::{
    hash::{BuildHasher, RandomState},
    sync::atomic::{AtomicU64, Ordering},
};

use super::words::words;

/// How many digits the number has. They are said one after the other.
const DIGITS: usize = 2;
/// "Zero" has too many names, and "one" is in too many sentences.
const FIRST: u8 = 2;
const LAST: u8 = 9;

const YES: &[&str] = &[
    "allow",
    "haan",
    "ok",
    "okay",
    "yeah",
    "yep",
    "yes",
    "जी",
    "हां",
    "हाँ",
    "ಸರಿ",
    "ಹೌದು",
    "ಹೂಂ",
];
const NO: &[&str] = &[
    "cancel",
    "dont",
    "never",
    "no",
    "nope",
    "not",
    "stop",
    "wait",
    "नहीं",
    "ना",
    "मत",
    "रुको",
    "ಇಲ್ಲ",
    "ನಿಲ್ಲಿಸು",
    "ಬೇಡ",
    "ಮಾಡಬೇಡ",
];
/// The names of the digits, each with what speech-to-text makes of them.
const NAMES: [&[&str]; 10] = [
    &["zero", "शून्य", "ಸೊನ್ನೆ"],
    &["one", "एक", "ಒಂದು"],
    &["two", "to", "too", "दो", "ಎರಡು"],
    &["three", "तीन", "ಮೂರು"],
    &["four", "for", "चार", "ನಾಲ್ಕು"],
    &["five", "पाँच", "पांच", "ಐದು"],
    &["six", "छह", "छः", "छै", "ಆರು"],
    &["seven", "सात", "ಏಳು"],
    &["eight", "ate", "आठ", "ಎಂಟು"],
    &["nine", "नौ", "ಒಂಬತ್ತು"],
];

/// A new number for a question, such as "4 7". The two digits differ.
pub fn number() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    // Every one of these has keys of its own, from the system.
    let mut random = RandomState::new().hash_one(COUNT.fetch_add(1, Ordering::Relaxed));
    let mut digits: Vec<u8> = (FIRST..=LAST).collect();
    let mut number: Vec<String> = Vec::with_capacity(DIGITS);
    for _ in 0..DIGITS {
        let at = random % digits.len() as u64;
        random /= digits.len() as u64;
        number.push(digits.remove(at as usize).to_string());
    }
    number.join(" ")
}

/// Whether somebody has said yes and exactly this number, and nothing that takes it back.
pub fn is_allowed(text: &str, number: &str) -> bool {
    let said = words(text);
    let has = |list: &[&str]| {
        said.iter().any(|said| {
            let is_same = |known: &&str| plain(known) == said.plain;
            list.iter().any(|known| is_same(&known))
        })
    };
    let wanted: Vec<u8> = digits(number).collect();
    let heard: Vec<u8> = said
        .iter()
        .flat_map(|word| {
            let named = NAMES
                .iter()
                .position(|names| names.iter().any(|name| plain(name) == word.plain));
            match named {
                Some(digit) => vec![digit as u8],
                None => digits(&word.plain).collect(),
            }
        })
        .collect();
    !wanted.is_empty() && heard == wanted && has(YES) && !has(NO)
}

/// Whether somebody says no, and nothing else. A few words may be around it.
pub fn is_refused(text: &str) -> bool {
    /// Whoever says more wants something else.
    const LONGEST: usize = 4;
    let said = words(text);
    let is_no = |word: &str| NO.iter().any(|no| plain(no) == word);
    let is_yes = |word: &str| YES.iter().any(|yes| plain(yes) == word);
    said.len() <= LONGEST
        && said.iter().any(|word| is_no(&word.plain))
        && !said.iter().any(|word| is_yes(&word.plain))
}

/// Written the way [`words`] writes what was said.
fn plain(text: &str) -> String {
    words(text).into_iter().map(|word| word.plain).collect()
}

/// The digits in a text, also "४" and "೪".
fn digits(text: &str) -> impl Iterator<Item = u8> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yes_needs_the_number() {
        for text in [
            "Yes, 4 7.",
            "Yes 47",
            "Yes, four seven.",
            "Okay, for seven!",
            "Allow 4, 7",
            "47, yes",
            "हाँ, चार सात।",
            "हाँ ४७",
            "ಹೌದು, ನಾಲ್ಕು ಏಳು.",
            "ಹೌದು 47",
            "ಸರಿ ೪ ೭",
        ] {
            assert!(is_allowed(text, "4 7"), "{text}");
        }
        for text in [
            "Yes.",
            "47",
            "Four seven",
            "Yes, 7 4.",
            "Yes, 4.",
            "Yes, 4 7 1.",
            "Yes, 48.",
            "No, not 47, yes?",
            "Do not allow 47",
            "Yes, don't. 47",
            "हाँ, सात चार।",
            "नहीं, 47, हाँ",
            "ಬೇಡ, 47, ಹೌದು",
            "Yes, forty-seven people came.",
            "",
        ] {
            assert!(!is_allowed(text, "4 7"), "{text}");
        }
        assert!(!is_allowed("Yes", ""));
    }

    #[test]
    fn a_no_needs_no_number() {
        for text in [
            "No.",
            "No, thanks.",
            "Don't do that!",
            "नहीं।",
            "मत करो",
            "ಬೇಡ",
            "ಇಲ್ಲ, ಬೇಡ",
        ] {
            assert!(is_refused(text), "{text}");
        }
        for text in [
            "Yes.",
            "No, send it to Bob instead.",
            "Not yes",
            "Okay",
            "",
            "47",
        ] {
            assert!(!is_refused(text), "{text}");
        }
    }

    #[test]
    fn every_question_has_a_number_of_its_own() {
        let numbers: Vec<String> = (0..200).map(|_| number()).collect();
        for number in &numbers {
            let digits: Vec<u8> = digits(number).collect();
            assert_eq!(digits.len(), DIGITS, "{number}");
            assert!(digits.iter().all(|digit| (FIRST..=LAST).contains(digit)));
            assert_ne!(digits[0], digits[1], "{number}");
            assert!(is_allowed(&format!("yes {number}"), number));
        }
        let different: std::collections::HashSet<_> = numbers.iter().collect();
        assert!(different.len() > 30, "{}", different.len());
    }
}
