//! The name that the user has given Sky-Dev, in what they say. Speech-to-text writes a
//! name the way it likes, and in the letters of the language it listens for. So names
//! are compared by how they sound.

use std::iter;

use super::words::{Word, words};

/// What people say before a name to be heard, in lower case and without marks.
const GREETINGS: &[&str] = &[
    "hello",
    "hey",
    "hi",
    "oh",
    "ok",
    "okay",
    "yo",
    "अरे",
    "ओके",
    "सुनो",
    "हाय",
    "हे",
    "हेलो",
    "हैलो",
    "ಏ",
    "ಓಕೆ",
    "ಕೇಳು",
    "ಹಲೋ",
    "ಹಾಯ",
    "ಹೇ",
];
/// A greeting has no more words than this.
const MOST_GREETINGS: usize = 2;
/// Names with fewer sounds have to sound exactly alike, and look alike as well: "Veda" is
/// no video.
const LONG_ENOUGH: usize = 4;

/// What was said, and whether Sky-Dev was called by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addressed {
    pub by_name: bool,
    /// Without the name, and without the greeting before it.
    pub text: String,
}

/// Takes the name off the beginning or the end of what was said.
pub fn without_name(text: &str, name: &str) -> Addressed {
    let all = words(text);
    let (name, length) = proper(name);
    let as_it_is = |by_name| Addressed {
        by_name,
        text: text.trim().to_owned(),
    };
    if name.sounds.is_empty() {
        return as_it_is(false);
    }
    let greetings = all
        .iter()
        .take(MOST_GREETINGS)
        .take_while(|word| is_greeting(word))
        .count();
    // "Hey Jarvis, open my mail" and "Jarvis, open my mail".
    if let Some(rest) = all.get(greetings..)
        && let Some(count) = begins_with(rest, &name, length)
    {
        let after = rest.get(count).map_or("", |word| word.from_here);
        return Addressed {
            by_name: true,
            text: after.trim().to_owned(),
        };
    }
    // "Open my mail, Jarvis" and "Bye Jarvis".
    for start in (0..all.len()).rev() {
        let rest = &all[start..];
        if begins_with(rest, &name, length) == Some(rest.len()) {
            let before = text.len() - rest[0].from_here.len();
            let text = text[..before].trim().trim_end_matches([',', '،', ';']);
            return Addressed {
                by_name: true,
                text: text.trim().to_owned(),
            };
        }
    }
    as_it_is(false)
}

/// The name without the "hey" that somebody has typed before it. `None` if there was
/// nothing like that.
pub fn without_greeting(name: &str) -> Option<&str> {
    let all = words(name);
    let greetings = all.iter().take_while(|word| is_greeting(word)).count();
    let rest = all.get(greetings).filter(|_| greetings > 0)?;
    Some(rest.from_here.trim())
}

/// How something is written and how it sounds.
#[derive(Debug, Default)]
struct Name {
    letters: String,
    sounds: String,
}

impl Name {
    fn of(words: &[Word<'_>]) -> Self {
        Self {
            letters: words.iter().map(|word| word.plain.as_str()).collect(),
            sounds: words.iter().map(|word| sounds(word.said)).collect(),
        }
    }

    /// Speech-to-text gets one sound of a longer name wrong now and then.
    fn is_like(&self, other: &Self) -> bool {
        let (one, two) = (self.sounds.as_bytes(), other.sounds.as_bytes());
        if one.is_empty() || one.first() != two.first() {
            return false;
        }
        if one.len().min(two.len()) >= LONG_ENOUGH {
            return distance(one, two) <= 1;
        }
        let (one, two) = (self.letters.as_bytes(), other.letters.as_bytes());
        // Letters of different scripts cannot be compared.
        let can_differ = match one.len().max(two.len()) {
            _ if !(self.letters.is_ascii() && other.letters.is_ascii()) => usize::MAX,
            0..6 => 1,
            _ => 2,
        };
        self.sounds == other.sounds && distance(one, two) <= can_differ
    }
}

/// The name itself, without the "hey" that somebody has typed before it, and how many
/// words it has.
fn proper(name: &str) -> (Name, usize) {
    let all = words(name);
    let greetings = all.iter().take_while(|word| is_greeting(word)).count();
    // Somebody may really call it "Hello".
    let from = if greetings == all.len() { 0 } else { greetings };
    let proper = &all[from..];
    (Name::of(proper), proper.len())
}

fn is_greeting(word: &Word<'_>) -> bool {
    GREETINGS.contains(&word.plain.as_str())
}

/// How many of the words the name takes up, if they begin with it. A name of one word may
/// have been written as two. As many as it has come first: "Computer" alone also sounds
/// like "Computer ji", and "ji" would be left.
fn begins_with(said: &[Word<'_>], name: &Name, length: usize) -> Option<usize> {
    iter::once(length).chain(1..=length + 1).find(|count| {
        let said = said.get(..*count);
        said.is_some_and(|said| Name::of(said).is_like(name))
    })
}

/// How many letters have to be changed, added or left out to make one of the other.
fn distance(one: &[u8], other: &[u8]) -> usize {
    let mut before: Vec<usize> = (0..=other.len()).collect();
    for (row, letter) in one.iter().enumerate() {
        let mut now = vec![row + 1];
        for (column, wanted) in other.iter().enumerate() {
            let change = before[column] + usize::from(letter != wanted);
            now.push(change.min(before[column + 1] + 1).min(now[column] + 1));
        }
        before = now;
    }
    before[other.len()]
}

/// The consonants of a word, each as one letter for how it sounds, and an "a" for a vowel
/// at the beginning. What speech-to-text mixes up is the same letter here: v and w, s
/// and sh, t and th. Two of the same in a row are one.
fn sounds(word: &str) -> String {
    let letters: Vec<char> = word.to_lowercase().chars().collect();
    let mut sounds = String::new();
    let mut add = |sound: char| {
        if !sounds.ends_with(sound) {
            sounds.push(sound);
        }
    };
    for (at, letter) in letters.iter().enumerate() {
        let next = letters.get(at + 1).copied().unwrap_or(' ');
        let is_first = at == 0;
        match *letter {
            'a' | 'e' | 'i' | 'o' | 'u' if is_first => add('a'),
            'b' => add('b'),
            // "Charles", "Cecilia", "Carla"
            'c' if next == 'h' => add('c'),
            'c' if matches!(next, 'e' | 'i' | 'y') => add('s'),
            'c' | 'k' | 'q' => add('k'),
            'x' => {
                add('k');
                add('s');
            }
            'd' => add('d'),
            'f' => add('f'),
            // "Philip"
            'p' if next == 'h' => add('f'),
            'p' => add('p'),
            'g' => add('g'),
            'h' if is_first => add('h'),
            'j' => add('j'),
            'l' => add('l'),
            'm' => add('m'),
            'n' => add('n'),
            'r' => add('r'),
            's' | 'z' => add('s'),
            't' => add('t'),
            'v' | 'w' => add('v'),
            'y' if matches!(next, 'a' | 'e' | 'i' | 'o' | 'u') => add('y'),
            letter => {
                if let Some(sound) = indian(letter, is_first) {
                    add(sound);
                }
            }
        }
    }
    sounds
}

/// The same for Devanagari and Kannada. Both have the same letters in the same places of
/// their part of Unicode.
fn indian(letter: char, is_first: bool) -> Option<char> {
    let code = u32::from(letter);
    let place = match code {
        0x0900..=0x097f => code - 0x0900,
        0x0c80..=0x0cff => code - 0x0c80,
        _ => return None,
    };
    Some(match place {
        // A nasal sound on the vowel before it.
        0x02 => 'n',
        0x05..=0x14 if is_first => 'a',
        0x15 | 0x16 | 0x58 | 0x59 => 'k',
        0x17 | 0x18 | 0x5a => 'g',
        0x1a | 0x1b => 'c',
        // The one with a dot is a z.
        0x5b => 's',
        0x1c | 0x1d => 'j',
        0x19 | 0x1e | 0x23 | 0x28 | 0x29 => 'n',
        0x1f | 0x20 | 0x24 | 0x25 => 't',
        0x21 | 0x22 | 0x26 | 0x27 | 0x5c | 0x5d => 'd',
        0x2a => 'p',
        0x2b | 0x5e => 'f',
        0x2c | 0x2d => 'b',
        0x2e => 'm',
        0x2f => 'y',
        0x30 | 0x31 => 'r',
        0x32..=0x34 => 'l',
        0x35 => 'v',
        0x36..=0x38 => 's',
        0x39 if is_first => 'h',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn are_alike(one: &str, other: &str) -> bool {
        Name::of(&words(one)).is_like(&Name::of(&words(other)))
    }

    #[test]
    fn a_name_sounds_the_same_in_every_script() {
        for (name, others) in [
            ("Jarvis", ["Jervis", "जार्विस", "ಜಾರ್ವಿಸ್"]),
            ("Nexus", ["Nexsus", "नेक्सस", "ನೆಕ್ಸಸ್"]),
            ("Friday", ["Fryday", "फ्राइडे", "ಫ್ರೈಡೇ"]),
            ("Shakti", ["Sakthi", "शक्ति", "ಶಕ್ತಿ"]),
            ("Raju", ["Raaju", "राजू", "ರಾಜು"]),
            ("Veda", ["Weda", "वेद", "ವೇದ"]),
            ("Lakshmi", ["Laxmi", "लक्ष्मी", "ಲಕ್ಷ್ಮಿ"]),
            ("Aarav", ["Arav", "आरव", "ಆರವ್"]),
        ] {
            for other in others {
                assert!(
                    are_alike(name, other),
                    "{name} {} and {other} {}",
                    sounds(name),
                    sounds(other)
                );
            }
        }
        for (one, other) in [
            ("Jarvis", "service"),
            ("Jarvis", "jar"),
            ("Nexus", "next"),
            ("Raju", "Raja ji"),
            ("Friday", "Saturday"),
            ("Veda", "Vera"),
            ("Veda", "video"),
        ] {
            assert!(!are_alike(one, other), "{one} and {other}");
        }
    }

    #[test]
    fn the_name_is_taken_off() {
        for (said, name, by_name, text) in [
            ("Hey Jarvis, open my mail.", "Jarvis", true, "open my mail."),
            ("Jarvis open my mail", "Hey Jarvis", true, "open my mail"),
            ("Open my mail, Jarvis.", "Jarvis", true, "Open my mail"),
            ("Bye Jarvis!", "Hey Jarvis", true, "Bye"),
            ("Close, Jervis", "Jarvis", true, "Close"),
            ("Jar vis, stop", "Jarvis", true, "stop"),
            ("Hey Jarvis.", "Jarvis", true, ""),
            ("Okay, hey Nexus", "Nexus", true, ""),
            ("जार्विस, मेल खोलो।", "Jarvis", true, "मेल खोलो।"),
            ("ಹೇ ಜಾರ್ವಿಸ್, ಮೇಲ್ ತೆರೆ.", "Jarvis", true, "ಮೇಲ್ ತೆರೆ."),
            ("ಬಾಯ್ ಜಾರ್ವಿಸ್", "Jarvis", true, "ಬಾಯ್"),
            (
                "Hey Big Ben, what time is it?",
                "Big Ben",
                true,
                "what time is it?",
            ),
            ("Computer ji, pause.", "Computer ji", true, "pause."),
            ("Bye Computer ji.", "Hey Computer ji", true, "Bye"),
            ("Computer, pause.", "Computer ji", true, "pause."),
            ("Jarvis two, continue.", "Jarvis two", true, "continue."),
            // Nobody was called.
            ("Hey, open my mail.", "Jarvis", false, "Hey, open my mail."),
            (
                "The service was good.",
                "Jarvis",
                false,
                "The service was good.",
            ),
            // Somebody else was talked about.
            (
                "I saw Jarvis yesterday.",
                "Jarvis",
                false,
                "I saw Jarvis yesterday.",
            ),
            ("Hello there", "", false, "Hello there"),
            ("", "Jarvis", false, ""),
        ] {
            let addressed = without_name(said, name);
            let text = text.to_owned();
            assert_eq!(addressed, Addressed { by_name, text }, "{said:?}, {name:?}");
        }
    }

    #[test]
    fn a_greeting_is_no_part_of_the_name() {
        for (name, bare) in [
            ("Hey Jarvis", Some("Jarvis")),
            ("ok hey Big Ben", Some("Big Ben")),
            ("हे जार्विस", Some("जार्विस")),
            ("Jarvis", None),
            // Somebody may really call it that.
            ("Hello", None),
            ("", None),
        ] {
            assert_eq!(without_greeting(name), bare, "{name}");
        }
    }

    #[test]
    fn letters_that_differ_are_counted() {
        for (one, other, changes) in [
            ("jrvs", "jrvs", 0),
            ("jrvs", "jrs", 1),
            ("jrs", "jrvs", 1),
            ("jrvs", "jrbs", 1),
            ("jrvs", "jrbd", 2),
            ("jrv", "jrvsn", 2),
            ("", "ab", 2),
        ] {
            let found = distance(one.as_bytes(), other.as_bytes());
            assert_eq!(found, changes, "{one} {other}");
        }
    }
}
