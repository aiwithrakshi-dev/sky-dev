//! The name that the user has given Sky-Dev, in what they say. Speech-to-text writes a
//! name the way it likes, and in the letters of the language it listens for. So names
//! are compared by how they sound.
//!
//! What is taken for the name is gone from the sentence, and the rest of it may change a
//! task. So nothing is guessed that could be something else: "मेरा" is not Meera, and a
//! "no" is never Neo.

use std::iter;

use super::{
    allow::belongs_to_an_answer,
    words::{BETWEEN_PIECES, Word, belongs_to_a_command, is_a_command, is_in, words},
};

/// What people say before a name to be heard, in lower case and without marks.
const GREETINGS: &[&str] = &[
    "hello",
    "hey",
    "hi",
    "namaskar",
    "namaskara",
    "namaste",
    "oh",
    "ok",
    "okay",
    "yo",
    "अरे",
    "ओके",
    "नमस्कार",
    "नमस्ते",
    "सुनो",
    "हाय",
    "हे",
    "हेलो",
    "हैलो",
    "ಏ",
    "ಓಕೆ",
    "ಕೇಳು",
    "ನಮಸ್ಕಾರ",
    "ನಮಸ್ತೆ",
    "ಹಲೋ",
    "ಹಾಯ್",
    "ಹೇ",
];
/// Of these, each also begins sentences that call nobody: "अरे, मेरा फ़ोन कहाँ है?" and
/// "Okay, any news?"
const CALLS_NOBODY: &[&str] = &["oh", "ok", "okay", "अरे", "ओके", "सुनो", "ಓಕೆ", "ಕೇಳು"];
/// A greeting has no more words than this.
const MOST_GREETINGS: usize = 2;
/// Names with fewer consonants have to sound alike, with every vowel: "Veda" is no video.
const LONG_ENOUGH: usize = 4;
/// With so many, one vowel may be another one in other letters: "Nexus" is "नेक्सस" in Hindi.
const NOT_SO_SHORT: usize = 3;
/// Common words that sound nearly like a name. "Hello sir" does not call Siri, and "Say it
/// again" is not for Sai.
const EVERYDAY: &[&str] = &[
    "any",
    "boy",
    "look",
    "ma'am",
    "make",
    "my",
    "say",
    "see",
    "sir",
    "son",
    "sorry",
    "they",
    "well",
    "तुम",
    "मेरा",
    "सर",
    "ಎಲ್ಲಿ",
    "ನೀನು",
    "ಸರ್",
];

/// What was said, and whether Sky-Dev was called by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addressed {
    pub by_name: bool,
    /// Without the name, and without the greeting before it.
    pub text: String,
}

/// Takes the name off the beginning or the end of what was said.
pub fn without_name(text: &str, name: &str) -> Addressed {
    let said = Sentence {
        text,
        words: words(text),
    };
    let (name, length) = proper(name);
    let addressed = |by_name, text: &str| Addressed {
        by_name,
        text: text.trim().to_owned(),
    };
    if name.sounds.is_empty() {
        return addressed(false, text);
    }
    // As many words as the name has come first: "Computer" alone also sounds like "Computer
    // ji", and "ji" would be left. A name of one word may have been written as two.
    let lengths = || iter::once(length).chain(1..=length + 1);
    let calls = |from, to| said.calls(from, to, &name, length);
    let all = said.words.len();
    let greetings = said
        .words
        .iter()
        .take(MOST_GREETINGS)
        .take_while(|word| is_greeting(word))
        .count();
    // "Hey Jarvis, open my mail" and "Jarvis, open my mail".
    let mut ends = lengths().map(|length| greetings + length);
    if let Some(end) = ends.find(|end| calls(greetings, *end)) {
        return addressed(true, said.split_at(end).1);
    }
    // "Open my mail, Jarvis" and "Bye Jarvis".
    let mut starts = lengths().filter_map(|length| all.checked_sub(length));
    if let Some(start) = starts.find(|start| calls(*start, all)) {
        let (before, _) = said.split_at(start);
        return addressed(true, before.trim().trim_end_matches([',', '،', ';']));
    }
    addressed(false, text)
}

/// What somebody has said, word by word.
struct Sentence<'a> {
    text: &'a str,
    words: Vec<Word<'a>>,
}

impl<'a> Sentence<'a> {
    /// What is before a word, and what begins with it.
    fn split_at(&self, word: usize) -> (&'a str, &'a str) {
        let rest = self.words.get(word).map_or("", |word| word.from_here);
        self.text.split_at(self.text.len() - rest.len())
    }

    /// Whether the words from `from` to `to` are the name, and call somebody.
    fn calls(&self, from: usize, to: usize, name: &Name, length: usize) -> bool {
        let Some(said) = self.words.get(from..to) else {
            return false;
        };
        let heard = Name::of(said);
        // Two words are easily alike by chance.
        let is_split = said.len() > length;
        if !is_split && heard.letters == name.letters {
            return true;
        }
        let Some(likeness) = heard.is_like(name, is_split) else {
            return false;
        };
        // "Sir, I am late" has the letters of Siri in it.
        if is_split && (said.iter().any(is_everyday) || self.has_a_mark(from, to - 1)) {
            return false;
        }
        // "Hey Neha", and not "Hey, any news?"
        let is_greeted = from.checked_sub(1).is_some_and(|before| {
            let word = &self.words[before];
            is_greeting(word) && !is_in(CALLS_NOBODY, &word.plain) && !self.has_a_mark(before, from)
        });
        let is_everyday = said.iter().all(is_everyday);
        match likeness {
            // "ಎಲ್ಲಾ" is "all", but "ಹೇ ಎಲ್ಲಾ" calls Ella.
            Likeness::Same if !is_everyday => true,
            Likeness::InOtherLetters if !is_everyday => is_greeted || self.stands_apart(from, to),
            Likeness::Same | Likeness::InOtherLetters => is_greeted,
            Likeness::Nearly => is_greeted && !is_everyday,
        }
    }

    /// Whether nothing else belongs to these words, at the beginning or at the end: there is a
    /// mark beside them, or something that needs no more words, as in "नेहा रुको".
    fn stands_apart(&self, from: usize, to: usize) -> bool {
        if to < self.words.len() {
            return self.has_a_mark(to - 1, to) || needs_no_more(self.split_at(to).1);
        }
        self.words.iter().take(from).all(is_greeting)
            || self.has_a_mark(from - 1, from)
            || needs_no_more(self.split_at(from).0)
    }

    /// Whether there is a mark somewhere between two words.
    fn has_a_mark(&self, one: usize, other: usize) -> bool {
        let (before, _) = self.split_at(other);
        let (first, _) = self.split_at(one);
        before[first.len()..].contains(BETWEEN_PIECES)
    }
}

/// Whether a text is a command that acts by itself, or an answer such as "yes, four seven".
fn needs_no_more(text: &str) -> bool {
    let all = words(text);
    let is_an_answer = !all.is_empty() && all.iter().all(|word| belongs_to_an_answer(&word.plain));
    is_an_answer || is_a_command(text)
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
    /// See [`sounds`].
    sounds: String,
}

/// How much something sounds like the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Likeness {
    Same,
    /// It may still mean something in the language of these letters: "सारा" is how Hindi
    /// writes Sara, and also its word for "all".
    InOtherLetters,
    /// One vowel is another one: "Rocky" for "Rakhi", and also "मेरा" for "Meera".
    Nearly,
}

impl Name {
    fn of(words: &[Word<'_>]) -> Self {
        Self {
            letters: words.iter().map(|word| word.plain.as_str()).collect(),
            sounds: words.iter().map(|word| sounds(word.said)).collect(),
        }
    }

    /// `is_split` says that it has more words than the name.
    fn is_like(&self, name: &Self, is_split: bool) -> Option<Likeness> {
        let has_same_letters = script(&self.letters) == script(&name.letters);
        let (heard, wanted) = if has_same_letters {
            (self.sounds.clone(), name.sounds.clone())
        } else {
            (in_any_script(&self.sounds), in_any_script(&name.sounds))
        };
        let changes = distance(heard.as_bytes(), wanted.as_bytes());
        let longest = heard.len().max(wanted.len());
        let (heard, wanted) = (consonants(&heard), consonants(&wanted));
        let (heard, wanted) = (heard.as_bytes(), wanted.as_bytes());
        if heard.first() != wanted.first() {
            return None;
        }
        let wrong = distance(heard, wanted);
        if heard.len().min(wanted.len()) >= LONG_ENOUGH {
            // Speech-to-text gets one sound of a longer name wrong now and then. But "always"
            // is not Alexa.
            let is_like = wrong <= usize::from(!is_split) && 2 * changes < longest;
            return is_like.then_some(Likeness::Same);
        }
        // An "a" stands for any vowel at the beginning.
        let consonants = wanted.iter().filter(|sound| **sound != b'a').count();
        match changes {
            _ if wrong > 0 => None,
            0 if has_same_letters => Some(Likeness::Same),
            0 => Some(Likeness::InOtherLetters),
            1 if is_split => None,
            1 if !has_same_letters && consonants >= NOT_SO_SHORT => Some(Likeness::InOtherLetters),
            1 => Some(Likeness::Nearly),
            _ => None,
        }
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
    is_in(GREETINGS, &word.plain)
}

/// Whether a word is said all day, or means something to Sky-Dev itself.
fn is_everyday(word: &Word<'_>) -> bool {
    is_in(EVERYDAY, &word.plain) || belongs_to_a_command(word) || belongs_to_an_answer(&word.plain)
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

/// How a word sounds: each consonant is a small letter, and each vowel a capital one. What
/// speech-to-text mixes up is the same letter here: v and w, s and sh, t and th, a long
/// vowel and a short one. In Hindi and Kannada, a ":" doubles the consonant before it.
fn sounds(word: &str) -> String {
    let letters: Vec<char> = word
        .to_lowercase()
        .chars()
        // These only say how the letters beside them are drawn.
        .filter(|letter| !matches!(letter, '\u{200c}' | '\u{200d}' | '\u{300}'..='\u{36f}'))
        .map(without_marks)
        .collect();
    let mut sounds = String::new();
    for at in 0..letters.len() {
        let last = sounds.chars().last();
        let Some(sound) = indian(&letters, at, last) else {
            // Two of the same in a row are one.
            for sound in latin(&letters, at, last).chars() {
                if !sounds.ends_with(sound) {
                    sounds.push(sound);
                }
            }
            continue;
        };
        sounds.push_str(sound);
        // At the end of a word, only Kannada says the "a" that nobody writes.
        let is_a_consonant = place(letters[at]).is_some_and(|place| (0x15..=0x39).contains(&place));
        if is_a_consonant && at + 1 == letters.len() && u32::from(letters[at]) >= KANNADA {
            sounds.push('A');
        }
    }
    sounds
}

/// "Zoë" is "Zoe", and "Śakti" is "Shakti".
const fn without_marks(letter: char) -> char {
    match letter {
        'à'..='å' | 'ā' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' => 'i',
        'ñ' | 'ń' => 'n',
        'ò'..='ö' | 'ø' | 'ō' => 'o',
        'ś' | 'ş' | 'š' | 'ṣ' => 's',
        'ù'..='ü' | 'ū' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        letter => letter,
    }
}

/// How a Latin letter sounds in its word. `last` is the sound before it.
fn latin(letters: &[char], at: usize, last: Option<char>) -> &'static str {
    let near = |at: Option<usize>| at.and_then(|at| letters.get(at)).copied();
    let (before, next) = (near(at.checked_sub(1)), near(Some(at + 1)));
    let is_vowel = |letter| matches!(letter, Some('a' | 'e' | 'i' | 'o' | 'u'));
    match letters[at] {
        'a' => "A",
        // "Meera" is "Mira", and "Charlie" is "Charley".
        'e' if matches!(before, Some('e' | 'i')) => "",
        'e' if next == Some('e') => "I",
        'e' if next == Some('y') && !is_vowel(near(Some(at + 2))) => "",
        'e' => "E",
        'i' => "I",
        // "Pooja" is "Puja".
        'o' if before == Some('o') => "",
        'o' if next == Some('o') => "U",
        'o' => "O",
        'u' => "U",
        'y' if !is_vowel(next) => "I",
        // Nobody hears it in "Kavya" and "Priya", but in "Yash" and "Maya".
        'y' if before.is_none() || next != Some('i') && is_a_vowel(last) && last != Some('I') => {
            "y"
        }
        // Between two vowels it tells Neha from a "no" in Hindi. In "Sarah" and "Bharti" it
        // is only written.
        'h' if before.is_none() || is_vowel(before) && is_vowel(next) => "h",
        'b' => "b",
        // "Charles", "Cecilia", "Carla"
        'c' if next == Some('h') => "c",
        'c' if matches!(next, Some('e' | 'i' | 'y')) => "s",
        'c' | 'k' | 'q' => "k",
        'x' => "ks",
        'd' => "d",
        'f' => "f",
        // "Philip"
        'p' if next == Some('h') => "f",
        'p' => "p",
        'g' => "g",
        'j' => "j",
        'l' => "l",
        'm' => "m",
        'n' => "n",
        'r' => "r",
        's' | 'z' => "s",
        't' => "t",
        // "Gowri" is "Gauri".
        'w' if is_vowel(before) && !is_vowel(next) => "U",
        'v' | 'w' => "v",
        _ => "",
    }
}

/// Where the letters of Kannada begin in Unicode. Those of Hindi come before them.
const KANNADA: u32 = 0x0c80;
/// The sign that takes the vowel off a consonant.
const NO_VOWEL: u32 = 0x4d;
/// The dot that makes a "z" of a "j".
const DOT: u32 = 0x3c;

/// Where the script of these letters begins in Unicode. `None` for Latin ones.
fn script(letters: &str) -> Option<u32> {
    let begins = |letter| place(letter).map(|place| u32::from(letter) - place);
    letters.chars().find_map(begins)
}

/// The place of a letter in its part of Unicode. Devanagari and Kannada have the same
/// letters in the same places.
fn place(letter: char) -> Option<u32> {
    match u32::from(letter) {
        code @ 0x0900..=0x097f => Some(code - 0x0900),
        code @ 0x0c80..=0x0cff => Some(code - 0x0c80),
        _ => None,
    }
}

/// How a letter of Hindi or Kannada sounds in its word. `last` is the sound before it.
fn indian(letters: &[char], at: usize, last: Option<char>) -> Option<&'static str> {
    let near = |at: Option<usize>| at.and_then(|at| letters.get(at)).copied().and_then(place);
    let place = place(letters[at])?;
    let (before, next) = (near(at.checked_sub(1)), near(Some(at + 1)));
    let is_behind_a_consonant = before == Some(NO_VOWEL);
    let is_silent_at_the_end = u32::from(letters[at]) < KANNADA;
    let sound = match place {
        // A nasal sound on the vowel before it.
        0x02 => "n",
        // "ऋषि" and "कृष्ण"
        0x0b | 0x43 => "rI",
        0x15 | 0x16 | 0x58 | 0x59 => "k",
        0x17 | 0x18 | 0x5a => "g",
        0x1a | 0x1b => "c",
        0x5b => "z",
        0x1c | 0x1d if next == Some(DOT) => "z",
        0x1c | 0x1d => "j",
        0x19 | 0x1e | 0x23 | 0x28 | 0x29 => "n",
        0x1f | 0x20 | 0x24 | 0x25 => "t",
        0x21 | 0x22 | 0x26 | 0x27 | 0x5c | 0x5d => "d",
        0x2a => "p",
        0x2b | 0x5e => "f",
        0x2c | 0x2d => "b",
        0x2e => "m",
        // Nobody hears it in "काव्या" and "प्रिया", but in "माया". In "जय" it is a vowel.
        0x2f if before.is_none() => "y",
        0x2f if is_behind_a_consonant => "",
        0x2f if next == Some(NO_VOWEL) || next.is_none() && is_silent_at_the_end => "I",
        0x2f if last == Some('I') || next.is_some_and(|next| vowel(next) == "I") => "",
        0x2f => "y",
        0x30 | 0x31 => "r",
        0x32..=0x34 => "l",
        0x35 => "v",
        0x36..=0x38 => "s",
        0x39 if !is_behind_a_consonant => "h",
        _ => vowel(place),
    };
    let is_doubled = is_behind_a_consonant && last.is_some_and(|last| sound.starts_with(last));
    Some(if is_doubled { ":" } else { sound })
}

/// The vowel that a letter or a sign of Hindi or Kannada stands for.
fn vowel(place: u32) -> &'static str {
    match place {
        0x05 | 0x06 | 0x3e => "A",
        0x07 | 0x08 | 0x3f | 0x40 => "I",
        0x09 | 0x0a | 0x41 | 0x42 => "U",
        0x0d..=0x0f | 0x45..=0x47 => "E",
        0x10 | 0x48 => "AI",
        0x11..=0x13 | 0x49..=0x4b => "O",
        0x14 | 0x4c => "AU",
        _ => "",
    }
}

/// What every script writes of these sounds. Inside a word, Hindi and Kannada leave out the
/// "a". English doubles a letter where nobody hears it, and mostly has no letter of its own
/// for a "z".
fn in_any_script(sounds: &str) -> String {
    let last = sounds.len().saturating_sub(1);
    let written = |(at, sound)| match sound {
        ':' => None,
        'A' if ![0, last].contains(&at) => None,
        'z' => Some('s'),
        _ => Some(sound),
    };
    sounds.char_indices().filter_map(written).collect()
}

/// The consonants among these sounds, with an "a" for any vowel at the beginning. Two of the
/// same in a row are one.
fn consonants(sounds: &str) -> String {
    let mut consonants = String::new();
    for (at, sound) in sounds.char_indices() {
        let sound = match sound {
            _ if is_a_vowel(Some(sound)) && at == 0 => 'a',
            _ if is_a_vowel(Some(sound)) || sound == ':' => continue,
            _ => sound,
        };
        if !consonants.ends_with(sound) {
            consonants.push(sound);
        }
    }
    consonants
}

fn is_a_vowel(sound: Option<char>) -> bool {
    sound.is_some_and(|sound| sound.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn are_alike(one: &str, other: &str) -> bool {
        let (one, other) = (Name::of(&words(one)), Name::of(&words(other)));
        other.is_like(&one, false).is_some()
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
            ("Krishna", ["Krisna", "कृष्णा", "ಕೃಷ್ಣ"]),
            ("Priya", ["Pria", "प्रिया", "ಪ್ರಿಯಾ"]),
            ("Gauri", ["Gowri", "गौरी", "ಗೌರಿ"]),
            ("Pooja", ["Puja", "पूजा", "ಪೂಜಾ"]),
            ("Rahul", ["Raahul", "राहुल", "ರಾಹುಲ್"]),
            ("Rishi", ["Rishee", "ऋषि", "ಋಷಿ"]),
            ("Zara", ["Zarah", "ज़ारा", "ಜ಼ಾರಾ"]),
            ("Max", ["Maks", "मैक्स", "ಮ್ಯಾಕ್ಸ್"]),
            ("Śakti", ["Shakti", "शक्ति", "ಶಕ್ತಿ"]),
            ("Zoë", ["Zoe", "ज़ोई", "Zoe\u{308}"]),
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
            ("Alexa", "always"),
            ("Neha", "नहीं"),
            ("Sai", "सही"),
            ("Rocky", "रुको"),
            ("Mithu", "मत"),
            ("Buddy", "ಬೇಡ"),
            ("Nilesh", "ನಿಲ್ಲಿಸು"),
            ("ज़ारा", "सारा"),
            ("ನೀನಾ", "ನಾನು"),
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
            ("Namaste Nexus, stop.", "Nexus", true, "stop."),
            ("नमस्ते नेहा, मेल खोलो।", "Neha", true, "मेल खोलो।"),
            ("ನಮಸ್ಕಾರ ನೇಹಾ, ಮೇಲ್ ತೆರೆ.", "Neha", true, "ಮೇಲ್ ತೆರೆ."),
            ("ಹಾಯ್ ನೇಹಾ, ಮೇಲ್ ತೆರೆ.", "Neha", true, "ಮೇಲ್ ತೆರೆ."),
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
            ("Neha, stop.", "Neha", true, "stop."),
            ("Will you open my mail?", "Will", true, "you open my mail?"),
            // Typed in English, and said in another language.
            ("हे नेहा, मेरा मेल खोलो।", "Neha", true, "मेरा मेल खोलो।"),
            ("नेहा, बॉब को भेजो।", "Neha", true, "बॉब को भेजो।"),
            ("मेल खोलो, नेहा।", "Neha", true, "मेल खोलो"),
            ("नेहा रुको", "Neha", true, "रुको"),
            ("नेहा बंद करो।", "Neha", true, "बंद करो।"),
            ("बंद करो नेहा।", "Neha", true, "बंद करो"),
            ("नेहा जारी रखो", "Neha", true, "जारी रखो"),
            ("नेहा हाँ चार सात", "Neha", true, "हाँ चार सात"),
            ("ನೇಹಾ ಬಂದ್ ಮಾಡು.", "Neha", true, "ಬಂದ್ ಮಾಡು."),
            ("बाय नेहा।", "Neha", true, "बाय"),
            ("अरे नेहा।", "Neha", true, ""),
            ("नेक्सस, रुको।", "Nexus", true, "रुको।"),
            ("ಸಾರಾ, ನಿಲ್ಲಿಸು.", "Sara", true, "ನಿಲ್ಲಿಸು."),
            // This is also the word for "all".
            ("ಹೇ ಎಲ್ಲಾ, ಮೇಲ್ ತೆರೆ.", "Ella", true, "ಮೇಲ್ ತೆರೆ."),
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

    /// With a "hey", a short name is found the way that speech-to-text usually writes it.
    #[test]
    fn a_short_name_can_be_called_in_every_language() {
        for (name, english, hindi, kannada) in [
            ("Neha", &["Neha", "Naha"][..], &["नेहा"][..], &["ನೇಹಾ"][..]),
            ("Meera", &["Meera", "Mira"], &["मीरा"], &["ಮೀರಾ"]),
            ("Rekha", &["Rekha", "Reka"], &["रेखा"], &["ರೇಖಾ"]),
            ("Rakhi", &["Rakhi", "Rocky"], &["राखी"], &["ರಾಖಿ"]),
            ("Sita", &["Sita", "Seetha"], &["सीता"], &["ಸೀತಾ"]),
            ("Mithu", &["Mithu", "Mittu"], &["मिठू", "मिट्ठू"], &["ಮಿಥು"]),
            ("Nina", &["Nina", "Neena"], &["नीना"], &["ನೀನಾ"]),
            ("Leela", &["Leela", "Lila"], &["लीला"], &["ಲೀಲಾ"]),
            ("Anu", &["Anu", "Annu"], &["अनु", "अन्नु"], &["ಅನು"]),
            ("Ravi", &["Ravi", "Ravee"], &["रवि", "रवी"], &["ರವಿ"]),
            ("Sara", &["Sara", "Sarah"], &["सारा"], &["ಸಾರಾ"]),
            ("Siri", &["Siri"], &["सिरी"], &["ಸಿರಿ"]),
            ("Maya", &["Maya"], &["माया"], &["ಮಾಯಾ"]),
            ("Theo", &["Theo", "Teo"], &["थियो", "थिओ"], &["ಥಿಯೋ"]),
            ("Neo", &["Neo"], &["नियो", "निओ"], &["ನಿಯೋ"]),
            ("Will", &["Will"], &["विल"], &["ವಿಲ್"]),
            ("Mike", &["Mike"], &["माइक"], &["ಮೈಕ್"]),
            ("Rocky", &["Rocky"], &["रॉकी"], &["ರಾಕಿ"]),
            ("Buddy", &["Buddy"], &["बडी", "बड्डी"], &["ಬಡ್ಡಿ"]),
            ("Ella", &["Ella", "Ela"], &["एला"], &["ಎಲ್ಲಾ"]),
        ] {
            for (hey, written, wish) in [
                ("Hey", english, "open my mail."),
                ("हे", hindi, "मेल खोलो।"),
                ("ಹೇ", kannada, "ಮೇಲ್ ತೆರೆ."),
            ] {
                for called in written {
                    let said = format!("{hey} {called}, {wish}");
                    let addressed = without_name(&said, name);
                    assert!(addressed.by_name, "{said}, {name}");
                    assert_eq!(addressed.text, wish, "{said}, {name}");
                }
            }
        }
    }

    /// Whatever is taken for the name is gone: a "no", a "not", a digit of the answer.
    #[test]
    fn what_people_say_to_each_other_is_no_name() {
        for said in [
            "No.",
            "Not now.",
            "Stop!",
            "Continue.",
            "Yes, four nine.",
            "Nine o'clock.",
            "The mail is there.",
            "They are here.",
            "Well, I think so.",
            "We'll see.",
            "Make it bigger.",
            "Any news?",
            "Hey, any news?",
            "Sir, I am late.",
            "Hello sir.",
            "Sorry, sir.",
            "Say it again.",
            "Hey, look at that.",
            "Sit down.",
            "Always lock the door.",
            "नहीं।",
            "ना।",
            "रुको!",
            "मत भेजो।",
            "अभी भेजना नहीं।",
            "हाँ, चार सात।",
            "मेरी माँ का फ़ोन आया है।",
            "अरे, मेरा फ़ोन कहाँ है?",
            "हेलो, मेरा नाम रवि है।",
            "सर, मैं कल आऊँगा।",
            "ठीक है, मैं बता देता हूँ सर।",
            "हेलो सर।",
            "सारा काम हो गया है।",
            "सुनो, सारा सामान ले आओ।",
            "तुम भी चलो ना।",
            "सुनो, नया मेल आया है।",
            "फ़ोन रखो।",
            "सही है।",
            "बड़ी देर हो गई।",
            "मीठा खाओगे?",
            "लो, पानी पियो।",
            "माइक बंद करो।",
            "ज़रा वापस जाओ।",
            "राजा की कहानी सुनाओ।",
            "ಬೇಡ.",
            "ಇಲ್ಲ.",
            "ನಿಲ್ಲಿಸು!",
            "ಕಳಿಸೋದು ಬೇಡ.",
            "ನಾನು ನಾಳೆ ಬರ್ತೀನಿ.",
            "ನಿನ್ನ ಕೆಲಸ ಆಯ್ತಾ?",
            "ಹೇ ನೀನು, ಇಲ್ಲಿ ಬಾ.",
            "ಸರ್, ನಾಳೆ ಕೊಡ್ತೀನಿ.",
            "ಎಲ್ಲಾ ಸರಿ ಇದೆ.",
            "ಹೇ ಎಲ್ಲಿ ಹೋದೆ?",
            "ಮತ್ತೆ ಏನು ಸಮಾಚಾರ?",
            "ಗೊತ್ತು ಬಿಡು.",
        ] {
            for name in [
                "Neha", "Meera", "Rekha", "Rakhi", "Sita", "Mithu", "Nina", "Leela", "Anu", "Siri",
                "Sara", "Sai", "Nilesh", "Maya", "Theo", "Neo", "Will", "Mike", "Rocky", "Buddy",
                "Ella", "Jarvis", "Nexus", "Alexa", "Krishna", "Quentin",
            ] {
                let as_it_is = Addressed {
                    by_name: false,
                    text: said.to_owned(),
                };
                assert_eq!(without_name(said, name), as_it_is, "{said}, {name}");
            }
        }
        // The same, if the name was typed in these letters.
        for (said, name) in [
            ("मेरा फ़ोन कहाँ है?", "मीरा"),
            ("नहीं।", "नेहा"),
            ("सर, मैं कल आऊँगा।", "सारा"),
            ("ನಿನ್ನ ಕೆಲಸ ಆಯ್ತಾ?", "ನೀನಾ"),
        ] {
            assert!(!without_name(said, name).by_name, "{said}, {name}");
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
