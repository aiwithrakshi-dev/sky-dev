//! From a name as the user types it to the sounds that the model listens for.

use crate::{
    WakeError,
    dictionary::Dictionary,
    indic, latin,
    sounds::{self, Way},
};

/// Fewer sounds than this happen by chance all the time.
const FEWEST_SOUNDS: usize = 4;
const MOST_WORDS: usize = 5;
/// Nobody says more than this in one breath to open something.
const MOST_LETTERS: usize = 60;
/// How many ways to say a word, or all words, are listened for. More of them
/// find more speakers, and also more that is something else.
const MOST_WAYS: usize = 32;
/// How unlikely the second reading of a word is.
const SECOND_READING: u32 = 2;
/// How unlikely it is that an English word is read letter by letter. Many names
/// in the dictionary are Indian ones as Americans say them: "Raju" is "raa-yoo".
const BY_LETTERS: u32 = 3;

/// Said all day, so none of them can be a name. Greetings are fine before one.
#[rustfmt::skip]
const EVERYDAY: [&str; 100] = [
    "a", "again", "all", "and", "are", "back", "bye", "can", "cancel", "close", "come",
    "continue", "do", "excuse", "fine", "for", "go", "good", "goodbye", "hello", "help",
    "here", "hey", "hi", "how", "i", "is", "it", "listen", "look", "me", "morning", "my",
    "next", "night", "no", "now", "oh", "ok", "okay", "on", "open", "please", "right", "see",
    "sir", "sorry", "start", "stop", "thank", "thanks", "that", "the", "there", "this", "to",
    "wait", "wake", "welcome", "well", "what", "when", "where", "who", "why", "yeah", "yes",
    "you", "your",
    "नमस्ते", "नमस्कार", "हेलो", "हैलो", "हाय", "हे", "अरे", "ओके", "ठीक", "है", "हाँ", "हां", "नहीं", "रुको",
    "खोलो", "बंद", "करो", "सुनो", "धन्यवाद",
    "ನಮಸ್ತೆ", "ನಮಸ್ಕಾರ", "ಹಲೋ", "ಹಾಯ್", "ಹೇ", "ಓಕೆ", "ಸರಿ", "ಹೌದು", "ಇಲ್ಲ", "ಬೇಡ", "ನಿಲ್ಲಿಸು", "ಕೇಳು",
];

/// "0" to "9". Whoever types "Nexus 7" says "seven".
const DIGITS: [&str; 10] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Script {
    Latin,
    Devanagari,
    Kannada,
}

/// A word in small letters: only a to z, or one of the Indian scripts.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Word {
    script: Script,
    text: String,
}

/// Something to listen for.
#[derive(Debug, Clone)]
pub(crate) struct Phrase {
    pub words: usize,
    /// How it may be said, the likeliest first.
    pub ways: Vec<Way>,
}

/// Whether a name can be told from everything else that is said.
pub(crate) fn check(name: &str) -> Result<(), WakeError> {
    let words = split(name)?;
    if words
        .iter()
        .all(|word| EVERYDAY.contains(&word.text.as_str()))
    {
        return Err(WakeError::Everyday);
    }
    let sounds: usize = words.iter().map(Word::fewest_sounds).sum();
    if sounds < FEWEST_SOUNDS {
        return Err(WakeError::TooShort);
    }
    Ok(())
}

/// What to listen for. Takes short and everyday words as well, because "stop" is
/// a good word while Sky-Dev speaks.
pub(crate) fn phrase(name: &str, dictionary: &Dictionary) -> Result<Phrase, WakeError> {
    let words = split(name)?;
    let nothing = vec![Way {
        cost: 0,
        sounds: Vec::new(),
    }];
    let ways = words.iter().fold(nothing, |so_far, word| {
        sounds::join(&so_far, &word.ways(dictionary), MOST_WAYS)
    });
    Ok(Phrase {
        words: words.len(),
        ways,
    })
}

impl Word {
    fn readings(&self) -> Vec<Vec<sounds::Sound>> {
        match self.script {
            Script::Latin => latin::readings(&self.text),
            script => indic::readings(&self.text, script),
        }
    }

    fn fewest_sounds(&self) -> usize {
        self.readings().iter().map(Vec::len).min().unwrap_or(0)
    }

    fn ways(&self, dictionary: &Dictionary) -> Vec<Way> {
        let known = match self.script {
            Script::Latin => dictionary.find(&self.text),
            _ => None,
        };
        let is_plain = known.is_some() && EVERYDAY.contains(&self.text.as_str());
        let unlikely = if known.is_some() { BY_LETTERS } else { 0 };
        let mut readings: Vec<Way> = known
            .into_iter()
            .map(|sounds| Way { cost: 0, sounds })
            .collect();
        if !is_plain {
            let costs = (unlikely..).step_by(SECOND_READING as usize);
            let read = self.readings().into_iter().zip(costs);
            readings.extend(read.map(|(reading, cost)| Way {
                cost,
                sounds: sounds::with_stress(&reading),
            }));
        }
        let mut ways: Vec<Way> = readings
            .iter()
            .flat_map(|way| sounds::variants(way, MOST_WAYS))
            .collect();
        sounds::keep_best(&mut ways, MOST_WAYS);
        ways
    }
}

/// Takes a name apart. Everything that is no letter is only a gap.
fn split(name: &str) -> Result<Vec<Word>, WakeError> {
    if name.trim().is_empty() {
        return Err(WakeError::Empty);
    }
    if name.chars().count() > MOST_LETTERS {
        return Err(WakeError::TooLong);
    }
    let mut words: Vec<Word> = Vec::new();
    // Whether the next letter belongs to the last word.
    let mut goes_on = false;
    for letter in name.chars().flat_map(char::to_lowercase) {
        // "O’Brien" and "J.A.R.V.I.S." are one word each. The others are
        // invisible, and only say how letters are drawn.
        if matches!(letter, '\'' | '’' | '‘' | '.' | '\u{200C}' | '\u{200D}')
            || ('\u{300}'..='\u{36F}').contains(&letter)
        {
            continue;
        }
        if let Some(digit) = letter.to_digit(10).or_else(|| indic::digit(letter)) {
            words.push(Word {
                script: Script::Latin,
                text: DIGITS[digit as usize].to_owned(),
            });
            goes_on = false;
            continue;
        }
        let (script, letters) = match indic::script_of(letter) {
            // The signs that end a sentence.
            Some(_) if matches!(letter, '।' | '॥' | '॰') => {
                goes_on = false;
                continue;
            }
            Some(script) => (script, letter.to_string()),
            None => match plain(letter) {
                Some(letters) => (Script::Latin, letters.to_owned()),
                None if letter.is_alphabetic() => return Err(WakeError::Script),
                None => {
                    goes_on = false;
                    continue;
                }
            },
        };
        match words.last_mut() {
            Some(word) if goes_on && word.script == script => word.text.push_str(&letters),
            _ => words.push(Word {
                script,
                text: letters,
            }),
        }
        goes_on = true;
    }
    // Signs that stand for nothing on their own.
    words.retain(|word| word.fewest_sounds() > 0);
    if words.is_empty() {
        return Err(WakeError::NoLetters);
    }
    if words.len() > MOST_WORDS {
        return Err(WakeError::TooLong);
    }
    Ok(words)
}

/// A Latin letter without the marks on it, the way that names from India are
/// written with them: "Śakti" is "Shakti".
fn plain(letter: char) -> Option<&'static str> {
    const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
    if let Some(at) = LETTERS.find(letter) {
        return LETTERS.get(at..=at);
    }
    let plain = match letter {
        'à'..='å' | 'ă' | 'ą' => "a",
        'ā' => "aa",
        'æ' => "ae",
        'ç' | 'ć' | 'č' => "ch",
        'ḍ' | 'ď' | 'đ' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ğ' | 'ġ' => "g",
        'ḥ' => "h",
        'ì'..='ï' | 'ĭ' | 'į' | 'ı' => "i",
        'ī' => "ee",
        'ḷ' | 'ḻ' | 'ł' | 'ľ' => "l",
        'ṁ' | 'ṃ' => "m",
        'ñ' | 'ń' | 'ň' | 'ṅ' | 'ṇ' | 'ṉ' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ř' | 'ṟ' => "r",
        'ṛ' => "ri",
        'ß' => "ss",
        'ś' | 'ş' | 'š' | 'ș' | 'ṣ' => "sh",
        'ṭ' | 'ţ' | 'ť' | 'ț' => "t",
        'ù'..='ü' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ū' => "oo",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' => "z",
        'ž' => "zh",
        _ => return None,
    };
    Some(plain)
}
