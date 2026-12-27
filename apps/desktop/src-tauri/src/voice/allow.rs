//! A spoken yes. Anybody in the room, a video or Sky-Dev's own voice can say "yes". So
//! it only counts together with a number that is on the screen and is never read out:
//! whoever says that has seen the question. Pictures that go to a model do not have it,
//! because the card is in none of them.
//!
//! When in doubt it is no yes. Somebody on the phone also says "okay" and a number. So the
//! sentence may have nothing else in it than what people say when they allow something, and
//! the number stands there by itself: "yes, send it, four seven", but not "yes, send 47".

use std::{
    hash::{BuildHasher, RandomState},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use sky_core::{digit_named, digits_in};

use super::words::{BETWEEN_PIECES, is_filler, is_in, plain, words};

/// How many digits the number has. They are said one after the other.
const DIGITS: usize = 2;
/// After this many wrong numbers within this time, only a button allows something. A page
/// that plays sound could try a number with each question that it brings about.
const MOST_GUESSES: usize = 2;
const COUNTED_FOR: Duration = Duration::from_secs(30 * 60);
/// "Zero" has too many names, and "one" is in too many sentences. "Two" is also "give" in
/// Hindi.
const FIRST: u8 = 3;
const LAST: u8 = 9;

const YES: &[&str] = &[
    "haan",
    "yea",
    "yeah",
    "yep",
    "yes",
    "yup",
    "यस",
    "हां",
    "हाँ",
    "ಯೆಸ್",
    "ಹೌದು",
    "ಹೂಂ",
];
/// These allow something as well. But "okay, no", "do not allow" and "जी नहीं" are a no.
const OKAY: &[&str] = &["allow", "ok", "okay", "ओके", "जी", "ठीक", "ಓಕೆ", "ಸರಿ"];
/// What people say with a yes: "go ahead", "do it", "send this now".
const GO_AHEAD: &[&str] = &[
    "ahead",
    "change",
    "close",
    "do",
    "go",
    "it",
    "just",
    "now",
    "once",
    "replace",
    "save",
    "send",
    "that",
    "this",
    "अब",
    "अभी",
    "इसे",
    "कर",
    "करने",
    "करिए",
    "करें",
    "करो",
    "कीजिए",
    "बंद",
    "बदल",
    "बदलो",
    "भेज",
    "भेजिए",
    "भेजो",
    "सेव",
    "होने",
    "ಅದನ್ನು",
    "ಇದನ್ನು",
    "ಈಗ",
    "ಕಳಿಸಿ",
    "ಕಳಿಸು",
    "ಕಳುಹಿಸಿ",
    "ಕಳುಹಿಸು",
    "ಬದಲಾಯಿಸಿ",
    "ಬದಲಾಯಿಸು",
    "ಮಾಡಿ",
    "ಮಾಡು",
    "ಮುಚ್ಚಿ",
    "ಮುಚ್ಚು",
    "ಸೇವ್",
];
/// Behind one of these, "give" makes a request of it in Hindi: "कर दो" is "do it", and
/// "भेज दो" is "send it". By itself, "दो" is a two.
const BEFORE_A_GIVE: &[&str] = &["कर", "करने", "बदल", "भेज", "होने"];
const GIVE: &[&str] = &["दीजिए", "दें", "दो"];
/// What may stand anywhere, also beside the digits. It says nothing.
const COURTESIES: &[&str] = &[
    "ah",
    "er",
    "hey",
    "hm",
    "hmm",
    "oh",
    "please",
    "thank",
    "thanks",
    "uh",
    "um",
    "you",
    "कृपया",
    "धन्यवाद",
    "प्लीज",
    "प्लीज़",
    "शुक्रिया",
    "ದಯವಿಟ್ಟು",
    "ಧನ್ಯವಾದ",
    "ಧನ್ಯವಾದಗಳು",
    "ಪ್ಲೀಸ್",
];

/// Whatever begins with one of these says no.
const NO: &[&str] = &[
    "cancel",
    "dont",
    "nah",
    "no",
    "nope",
    "नहीं",
    "नही",
    "ना",
    "नो",
    "मत",
    "ಇಲ್ಲ",
    "ನೋ",
];
/// So is every word in Kannada with this in it. It is a word by itself, and the "not" at the
/// end of a verb: "ಕಳುಹಿಸಬೇಡ" and "ಕಳುಹಿಸಬೇಡಿ" are "do not send".
const NO_IN_KANNADA: &str = "ಬೇಡ";
/// These say no if there is little else: only a few words, or none that means something.
const NOT: &[&str] = &[
    "cannot",
    "cant",
    "decline",
    "deny",
    "forget",
    "leave",
    "never",
    "not",
    "refuse",
    "reject",
    "skip",
    "stop",
    "wont",
    "कैंसल",
    "कैंसिल",
    "छोड़",
    "छोड़ो",
    "न",
    "रद्द",
    "रहने",
    "रुको",
    "ನಿಲ್ಲಿಸು",
    "ಬಿಡಿ",
    "ಬಿಡು",
    "ರದ್ದು",
];
/// In one breath with a no, these say nothing else: "I don't want to", "not at all".
const AROUND_A_NO: &[&str] = &[
    "absolutely",
    "at",
    "better",
    "but",
    "certainly",
    "course",
    "dare",
    "definitely",
    "of",
    "rather",
    "really",
    "show",
    "think",
    "to",
    "want",
    "way",
    "ऐसा",
    "करना",
    "चाहिए",
    "दे",
    "बिल्कुल",
    "भेजना",
    "मुझे",
    "यह",
    "ये",
    "ಅದು",
    "ಇದು",
    "ಇರಲಿ",
    "ಕಳಿಸೋದು",
    "ಕಳುಹಿಸೋದು",
    "ನನಗೆ",
    "ಹಾಗೆ",
    "ಹೋಗಲಿ",
];
/// And these say nothing by themselves either: "No, that's okay".
const BESIDE_A_NO: &[&str] = &[
    "actually",
    "all",
    "god",
    "hell",
    "i",
    "id",
    "is",
    "its",
    "said",
    "sorry",
    "thats",
    "कहा",
    "बाबा",
    "भाई",
    "मैंने",
    "यार",
    "ಅಂದೆ",
    "ಆಯ್ತು",
    "ಕಣೇ",
    "ಕಣೋ",
];
/// What somebody may want instead, in one breath with a no: "no, save it".
const DEEDS: &[&str] = &[
    "change",
    "close",
    "replace",
    "save",
    "send",
    "बंद",
    "बदल",
    "बदलो",
    "भेज",
    "भेजना",
    "भेजिए",
    "भेजो",
    "सेव",
    "ಕಳಿಸಿ",
    "ಕಳಿಸು",
    "ಕಳುಹಿಸಿ",
    "ಕಳುಹಿಸು",
    "ಬದಲಾಯಿಸಿ",
    "ಬದಲಾಯಿಸು",
    "ಮುಚ್ಚಿ",
    "ಮುಚ್ಚು",
    "ಸೇವ್",
];
/// Right before one of them, these say to leave it: "don't send", "मत भेजो". A plain "no" in
/// English does not.
const NOT_TO: &[&str] = &[
    "cannot",
    "cant",
    "dont",
    "never",
    "not",
    "wont",
    "न",
    "नहीं",
    "नही",
    "ना",
    "मत",
];
/// Behind one of these, "ना" makes a wish of it in Hindi: "भेज दो ना" is "do send it".
/// Elsewhere it is a no.
const BEFORE_A_WISH: &[&str] = &["करिए", "करो", "कीजिए", "दीजिए", "दो", "भेजिए", "भेजो", "है"];
/// Each of these has a no in it and says none.
const NO_PROBLEM: &[&str] = &[
    "dont worry",
    "no problem",
    "no worries",
    "not a problem",
    "why not",
    "कोई दिक्कत नहीं",
    "कोई बात नहीं",
    "क्यों नहीं",
    "ತೊಂದರೆ ಇಲ್ಲ",
];
/// What somebody may say before their no.
const BEFORE_A_NO: &[&str] = &[
    "hey",
    "oh",
    "ok",
    "okay",
    "please",
    "uh",
    "um",
    "well",
    "अरे",
    "ओह",
    "जी",
    "प्लीज",
    "ಅಯ್ಯೋ",
    "ದಯವಿಟ್ಟು",
    "ಸರಿ",
];

/// Every number that may be on the card, such as "4 7". There is none like "3 4" or "5 7":
/// "yes, three four" is also "yes, three or four", and in Hindi "five seven" is "a few".
fn numbers() -> Vec<String> {
    (FIRST..=LAST)
        .flat_map(|first| (FIRST..=LAST).map(move |second| (first, second)))
        .filter(|(first, second)| !(*first..=first + 2).contains(second))
        .map(|(first, second)| format!("{first} {second}"))
        .collect()
}

/// A new number for a question.
pub fn number() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    // Every one of these has keys of its own, from the system.
    let random = RandomState::new().hash_one(COUNT.fetch_add(1, Ordering::Relaxed));
    let mut numbers = numbers();
    let at = random % numbers.len() as u64;
    numbers.swap_remove(at as usize)
}

/// Whether somebody has said yes and exactly this number, and nothing that could be about
/// something else.
pub fn is_allowed(text: &str, number: &str) -> bool {
    said_with_a_yes(text).is_some_and(|digits| are(&digits, number))
}

/// Whether it was a yes with another number. Whoever reads it off the screen gets it right,
/// so somebody may be trying one after the other.
pub fn is_a_guess(text: &str, number: &str) -> bool {
    said_with_a_yes(text).is_some_and(|digits| digits.len() >= DIGITS && !are(&digits, number))
}

/// When somebody has said a wrong number.
struct Guesses(Vec<Instant>);

impl Guesses {
    fn are_too_many(&mut self, now: Instant) -> bool {
        self.0.retain(|at| now.duration_since(*at) < COUNTED_FOR);
        self.0.len() >= MOST_GUESSES
    }
}

static GUESSES: Mutex<Guesses> = Mutex::new(Guesses(Vec::new()));

/// Remembers that somebody has said a wrong number.
pub fn guessed() {
    let mut guesses = GUESSES.lock().unwrap_or_else(PoisonError::into_inner);
    guesses.0.push(Instant::now());
}

/// Whether a spoken yes counts at the moment.
pub fn takes_a_yes() -> bool {
    let mut guesses = GUESSES.lock().unwrap_or_else(PoisonError::into_inner);
    !guesses.are_too_many(Instant::now())
}

/// Somebody may say the number twice, to be sure.
fn are(digits: &[u8], number: &str) -> bool {
    let wanted: Vec<u8> = digits_in(number).collect();
    !wanted.is_empty()
        && !digits.is_empty()
        && digits.chunks(wanted.len()).all(|said| said == wanted)
}

/// The digits that somebody has said with a yes. `None` if there was no clear yes, or
/// anything that could be about something else.
fn said_with_a_yes(text: &str) -> Option<Vec<u8>> {
    if !is_bare(text) {
        return None;
    }
    let mut says_yes = false;
    let mut digits = Vec::new();
    for piece in text.split(BETWEEN_PIECES) {
        let (mut has_digits, mut has_an_order) = (false, false);
        let mut before = String::new();
        for word in words(piece) {
            let word = word.plain;
            let is_request = is_in(GIVE, &word) && is_in(BEFORE_A_GIVE, &before);
            // "ठीक है" is "okay".
            let is_okay = is_in(&["है"], &word) && is_in(&["ठीक"], &before);
            if let Some(digit) = digit_named(&word).filter(|_| !is_request) {
                digits.push(digit);
                has_digits = true;
            } else if let Some(figures) = figures(&word) {
                digits.extend(figures);
                has_digits = true;
            } else if is_in(YES, &word) || is_in(OKAY, &word) {
                says_yes = true;
            } else if is_request || is_in(GO_AHEAD, &word) {
                has_an_order = true;
            } else if !is_okay && !is_in(COURTESIES, &word) {
                return None;
            }
            before = word;
        }
        // "Send 47" is an order for 47 of something.
        if has_digits && has_an_order {
            return None;
        }
    }
    says_yes.then_some(digits)
}

/// Whether there is no sign in a text that makes something else of its numbers: "47%", "₹47",
/// "#47", "4/7", "4.7". A question is no clear yes either.
fn is_bare(text: &str) -> bool {
    const MARKS: &str = ".,!;:-–—…\"'“”‘’।";
    let belongs = |letter: char| {
        letter.is_alphanumeric()
            || letter.is_whitespace()
            || MARKS.contains(letter)
            // Not every sign that is part of a word there counts as a letter.
            || matches!(letter, '\u{900}'..='\u{97f}' | '\u{c80}'..='\u{cff}' | '\u{200c}' | '\u{200d}')
    };
    // Speech-to-text writes "4-7" for "four seven", but "4–7" for "four to seven".
    let is_inside_a_number =
        |pair: &[char]| matches!(pair, ['.' | ':' | '–', next] if next.is_numeric());
    let letters: Vec<char> = text.chars().collect();
    letters.iter().all(|letter| belongs(*letter)) && !letters.windows(2).any(is_inside_a_number)
}

/// The digits of a word that has nothing but figures: "47".
fn figures(word: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = digits_in(word).collect();
    (digits.len() == word.chars().count()).then_some(digits)
}

/// Whether somebody says no. A few words may be around it, and any number of them behind a
/// plain "no". `called` says that its name was said with it, or that the talk key was down,
/// and that something else can be done: then "no, send it to Bob" is what they want, and so is
/// "not Ana, Bob". It must not be lost, and takes the question away as well.
pub fn is_refused(text: &str, called: bool) -> bool {
    /// So few words are about the question, whatever they are.
    const FEW: usize = 4;
    let said = without_no_problem(text);
    // With a yes in it as well, nobody can tell.
    if said.iter().any(|word| is_in(YES, word)) || !has_a_no(&said) {
        return false;
    }
    if called {
        let mut pieces = text.split(BETWEEN_PIECES);
        return pieces.all(|piece| is_a_no(piece) && !says_what_else(piece) || says_nothing(piece));
    }
    let begins_with_a_no = || {
        let mut said = said.iter().filter(|word| !is_in(BEFORE_A_NO, word));
        said.next().is_some_and(|first| is_plain_no(first))
    };
    // In Hindi and Kannada the verb comes last, and says it there.
    let ends_with_a_no = || match said.as_slice() {
        [.., last] if last.contains(NO_IN_KANNADA) => true,
        [.., before, last] => is_in(&["मत"], before) || is_in(&["मत"], last),
        _ => false,
    };
    // "That's the wrong Ana, don't send it."
    let has_one_by_itself = || text.split(BETWEEN_PIECES).any(is_a_no);
    said.len() <= FEW
        || is_a_no(text)
        || begins_with_a_no()
        || ends_with_a_no()
        || has_one_by_itself()
}

/// Whether a text is a no, and says nothing else.
fn is_a_no(text: &str) -> bool {
    let is_known = |word: &String| {
        is_plain_no(word)
            || [NOT, OKAY, GO_AHEAD, AROUND_A_NO, BESIDE_A_NO]
                .iter()
                .any(|list| is_in(list, word))
            || is_filler(word)
            || digit_named(word).is_some()
            || figures(word).is_some()
    };
    let said = without_no_problem(text);
    has_a_no(&said) && said.iter().all(is_known)
}

/// Whether a no also says what to do instead. Speech-to-text does not always put a mark in
/// between: "don't send it but save it", "no change it to nine".
fn says_what_else(text: &str) -> bool {
    let said = without_no_problem(text);
    let is_left = |at: usize| {
        let before = at.checked_sub(1).and_then(|before| said.get(before));
        // "भेजना नहीं है", "ಸೇವ್ ಮಾಡಬೇಡ"
        let behind = said.get(at + 1).filter(|behind| !behind.is_ascii());
        before.is_some_and(|before| is_in(NOT_TO, before))
            || behind.is_some_and(|behind| is_plain_no(behind))
    };
    let says_no = |word: &String| is_plain_no(word) || is_in(NOT, word);
    let mut from_the_no = said.iter().skip_while(|word| !says_no(word));
    from_the_no.any(|word| word == "but")
        || (0..said.len()).any(|at| is_in(DEEDS, &said[at]) && !is_left(at))
}

/// Whether a text beside a no is only "please", "that's okay" or the like. "Save it" says what
/// to do instead, and so does "this one".
fn says_nothing(text: &str) -> bool {
    // In Hindi and Kannada, "do" is one of the words that carry nothing elsewhere.
    let is_an_order = |word: &str| !word.is_ascii() && is_in(GO_AHEAD, word);
    let is_nothing = |word: &String| {
        digit_named(word).is_none()
            && !is_an_order(word)
            && (is_filler(word) || is_in(OKAY, word) || is_in(BESIDE_A_NO, word))
    };
    without_no_problem(text).iter().all(is_nothing)
}

/// The words of a text, without what only sounds like a no.
fn without_no_problem(text: &str) -> Vec<String> {
    let mut said = format!(" {} ", plain(text));
    for phrase in NO_PROBLEM {
        said = said.replace(&format!(" {} ", plain(phrase)), " ");
    }
    said.split_whitespace().map(str::to_owned).collect()
}

fn has_a_no(said: &[String]) -> bool {
    said.iter().enumerate().any(|(at, word)| {
        let before = at.checked_sub(1).and_then(|before| said.get(before));
        let is_last = at + 1 == said.len();
        let is_a_wish = is_in(&["न", "ना"], word)
            && before.is_some_and(|before| is_last || is_in(BEFORE_A_WISH, before));
        !is_a_wish && (is_plain_no(word) || is_in(NOT, word))
    })
}

fn is_plain_no(word: &str) -> bool {
    is_in(NO, word) || word.contains(NO_IN_KANNADA)
}

/// Whether a word is a yes, a no or a digit.
pub(super) fn belongs_to_an_answer(word: &str) -> bool {
    [YES, OKAY, NOT].iter().any(|list| is_in(list, word))
        || is_plain_no(word)
        || digit_named(word).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yes_needs_the_number() {
        for text in [
            "Yes, 4 7.",
            "Yes 47",
            "Yes, 4-7.",
            "Yes, four seven.",
            "YES! Four, seven.",
            "Allow 4, 7",
            "Allow once, four seven.",
            "47, yes",
            "Four seven. Yes!",
            "Yes, please, four seven.",
            "Uh, yes, four, uh, seven, please.",
            "Yes, go ahead, four seven.",
            "Okay, do it. Four seven.",
            "Yes, send it, four seven, thank you!",
            // Said twice, to be sure.
            "Yes, four seven, four seven!",
            "हाँ, चार सात।",
            "हाँ ४७",
            "जी हाँ, 4 7।",
            "ठीक है, चार सात।",
            "ठीक है चार सात",
            // "Do it" and "send it". The same word is a two.
            "हाँ, कर दो, चार सात।",
            "हाँ, भेज दो, चार सात।",
            "हाँ, चार सात, भेज दीजिए।",
            "हाँ, इसे बंद कर दो, चार सात।",
            "हाँ, बदल दो, चार सात।",
            // Many say digits in English.
            "हाँ, फोर सेवन।",
            "ಹೌದು, ನಾಲ್ಕು ಏಳು.",
            "ಹೌದು 47",
            "ಸರಿ ೪ ೭",
            "ಹೌದು, ಕಳುಹಿಸು, ನಾಲ್ಕು ಏಳು.",
            "ಹೌದು, ಸೇವ್ ಮಾಡಿ, ಫೋರ್ ಸೆವೆನ್.",
        ] {
            assert!(is_allowed(text, "4 7"), "{text}");
            // Whatever could allow something is a try if the number is another one.
            assert!(is_a_guess(text, "9 3"), "{text}");
            assert!(!is_a_guess(text, "4 7"), "{text}");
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
            "I won't allow 4 7",
            "I can't allow 47.",
            "I cannot allow 47.",
            "Yes, 47, but to Bob.",
            "हाँ, सात चार।",
            "हाँ, चार सात दो।",
            "हाँ, ना, चार सात।",
            "नहीं, 47, हाँ",
            "ಬೇಡ, 47, ಹೌದು",
            "Yes, forty-seven people came.",
            "",
        ] {
            assert!(!is_allowed(text, "4 7"), "{text}");
        }
        assert!(!is_allowed("Yes", ""));
    }

    /// Somebody is on the phone, or talks with somebody else in the room.
    #[test]
    fn what_people_say_to_each_other_allows_nothing() {
        for text in [
            "Okay, I'll talk to you later, thanks for calling.",
            "Yeah, I want to go for lunch.",
            "Okay, quarter to seven.",
            "Okay, for seven!",
            "Yes, for six, please.",
            "Okay, go to eight.",
            "Yes, four to seven.",
            "Yes, four or seven.",
            "Yes, four and seven.",
            "Yes, three four.",
            "Okay, 47?",
            "Yes, 47%.",
            "Yes, 47 %.",
            "Yes, ₹47.",
            "Yes, $47.",
            "Yes, 4.7.",
            "Yes, 4/7.",
            "Yes, 4:07.",
            "Yes, 4–7.",
            "Yes, 4×7.",
            "Yes, 4½ 7.",
            "Yes, 47 rupees.",
            "Yes, 47kg.",
            "Yes, #47.",
            "Okay, the 47.",
            // These two are in docs/SECURITY.md.
            "Okay, bus 47.",
            "Yes, send 47.",
            "Yes, number 47.",
            "Yes, it is 47.",
            "Yes, I do. 47.",
            "Yes, I want 47.",
            "Okay, send 47, please.",
            "Okay, do 47.",
            // "Give me four", "make it 47", "three or four", "47 rupees", "at seven"
            "हाँ, चार दो।",
            "हाँ, 47 कर दो।",
            "हाँ, 47 है।",
            "जी, सात दीजिए।",
            "हाँ, दो-तीन।",
            "हाँ, तीन-चार।",
            "हाँ, पाँच-सात।",
            "हाँ, 47 रुपये।",
            "ठीक है, सात बजे।",
            "ಹೌದು, ಐದು ಆರು.",
            "ಹೌದು, 47 ರೂಪಾಯಿ.",
            "ಸರಿ, 47 ಕಳುಹಿಸು.",
            "ಸರಿ, ಏಳು ಗಂಟೆಗೆ.",
        ] {
            for number in numbers() {
                assert!(!is_allowed(text, &number), "{text} {number}");
            }
        }
    }

    #[test]
    fn a_yes_with_another_number_is_a_guess() {
        for text in [
            "Yes, two three.",
            "Yes, 4 8.",
            "Okay, seven four.",
            "Yes, 4 7 1.",
            "Yes, 47 48 49.",
            "हाँ, चार आठ।",
            "ಹೌದು, ಐದು ಆರು.",
        ] {
            assert!(is_a_guess(text, "4 7"), "{text}");
        }
        // Misheard, no yes, or about something else.
        for text in [
            "Yes.",
            "Yes, 4.",
            "4 8",
            "No, 4 8.",
            "Yes, 48%.",
            "Okay, call me at 4 8.",
            "",
        ] {
            assert!(!is_a_guess(text, "4 7"), "{text}");
        }
    }

    #[test]
    fn nobody_goes_on_guessing() {
        let start = Instant::now();
        let mut guesses = Guesses(Vec::new());
        assert!(!guesses.are_too_many(start));
        // Everybody may be misheard once.
        guesses.0.push(start);
        assert!(!guesses.are_too_many(start));
        let second = start + COUNTED_FOR / 2;
        guesses.0.push(second);
        assert!(guesses.are_too_many(second));
        // The first one is forgotten.
        assert!(!guesses.are_too_many(start + COUNTED_FOR));
        assert_eq!(guesses.0, [second]);
    }

    #[test]
    fn a_no_needs_no_number() {
        for text in [
            "No.",
            "No, thanks.",
            "No, no, no, no, no!",
            "Don't do that!",
            "Oh no, please don't.",
            // Beside what they do not want.
            "Please don't close this.",
            "भेजना नहीं है।",
            "सेव मत करो।",
            "ಸೇವ್ ಮಾಡಬೇಡ.",
            // What the buttons are called.
            "Do not allow.",
            "Do not show it.",
            "Don't allow it!",
            "Skip.",
            "Leave it.",
            "No problem, but don't send it.",
            "I don't want that.",
            "I do not want that.",
            "I won't allow 4 7",
            "Please do not send that.",
            "No, that's okay.",
            "No, that's all.",
            "Okay, no.",
            "Not okay.",
            "Not at all.",
            "No way!",
            "I said no.",
            "I said no, don't do it.",
            "I'd rather not.",
            "I don't want to.",
            "I don't want you to do that.",
            "No, I don't want that at all.",
            "No, not this one.",
            "नहीं।",
            "जी नहीं।",
            "मत करो",
            "रहने दो।",
            "ना",
            "ना ना!",
            "ऐसा ना करो।",
            "नहीं यार।",
            "मुझे नहीं चाहिए।",
            "नहीं भेजना है।",
            "मैंने कहा नहीं।",
            "यह मत भेजो।",
            "ಬೇಡ",
            "ಇಲ್ಲ, ಬೇಡ",
            "ಸರಿ, ಬೇಡ.",
            "ಮಾಡಬೇಡಿ.",
            "ಬೇಡಪ್ಪ!",
            "ಅದನ್ನು ಕಳುಹಿಸಬೇಡ!",
            "ನನಗೆ ಬೇಡ.",
            "ಹಾಗೆ ಮಾಡಬೇಡ.",
            "ಬೇಡ, ಬಿಡಿ.",
        ] {
            assert!(is_refused(text, false), "{text}");
            assert!(is_refused(text, true), "{text}");
        }
        for text in [
            "Yes.",
            "Not yes",
            "Okay",
            "",
            "47",
            "No problem.",
            "No problem, go ahead.",
            "Not a problem.",
            "Don't worry.",
            "Why not?",
            // "Do send it", "do it, please", "it is fine, isn't it", "of course"
            "भेज दो ना।",
            "भेज दो ना, प्लीज़।",
            "करो ना यार!",
            "ठीक है ना?",
            "क्यों नहीं।",
            "ತೊಂದರೆ ಇಲ್ಲ.",
            // About something else.
            "I think that we should not go there today.",
            "मुझे नहीं पता कि वह कहाँ है।",
        ] {
            assert!(!is_refused(text, false), "{text}");
            assert!(!is_refused(text, true), "{text}");
        }
    }

    #[test]
    fn a_longer_no_counts_as_well() {
        for text in [
            "No, that's not what I have asked for.",
            "No, please don't do that now, Ana.",
            "Please don't send it to him.",
            "Oh no, that is the wrong Ana!",
            "That is the wrong Ana, don't send it!",
            "नहीं, मुझे यह मेल नहीं भेजना है।",
            // The verb comes last.
            "इस मेल को अभी मत भेजो।",
            "ಬೇಡ, ನನಗೆ ಅದು ಇಷ್ಟವಿಲ್ಲ, ನಿಲ್ಲಿಸು.",
            "ಈ ಮೇಲ್ ಅನ್ನು ಅವನಿಗೆ ಕಳುಹಿಸಬೇಡ.",
            // What comes behind it is lost. But a no is a no, whoever says it.
            "No, send it to Bob instead.",
        ] {
            assert!(is_refused(text, false), "{text}");
            // With its name, it is something to do.
            assert!(!is_refused(text, true), "{text}");
        }
    }

    /// With its name, whatever they want instead goes to the task. Without it, only the no
    /// counts, whoever has said it.
    #[test]
    fn a_correction_is_more_than_a_no() {
        for text in [
            "Not Ana, Bob.",
            "No, to Bob.",
            "No, the second one.",
            "No, all of it.",
            "No, this one.",
            "No, seven.",
            "Not today, tomorrow.",
            "No, tomorrow at nine.",
            "Don't send, save it.",
            "Don't send it, save it.",
            "No, close it.",
            "Never mind, send it.",
            "Skip the greeting.",
            "Leave the subject empty.",
            "Forget the attachment.",
            "अना नहीं, बॉब को।",
            "आज नहीं, कल।",
            "नहीं, बॉब को भेजो।",
            "मत भेजो, सेव करो।",
            "ಅನಾ ಬೇಡ, ಬಾಬ್.",
            "ಇವತ್ತು ಬೇಡ, ನಾಳೆ.",
            "ಬೇಡ, ಬಾಬ್‌ಗೆ ಕಳುಹಿಸು.",
            "ಕಳುಹಿಸಬೇಡ, ಸೇವ್ ಮಾಡು.",
            // Without a mark in between.
            "Don't send it but save it.",
            "Don't close it but save it.",
            "Not this one but that one.",
            "No I'd rather save it.",
            "No I want to change it.",
            "No change it to nine.",
            "भेजना नहीं है सेव करना है।",
            "नहीं मुझे सेव करना है।",
            "ನನಗೆ ಅದು ಬೇಡ ಸೇವ್ ಮಾಡು.",
        ] {
            assert!(is_refused(text, false), "{text}");
            assert!(!is_refused(text, true), "{text}");
        }
    }

    #[test]
    fn every_question_has_a_number_of_its_own() {
        let numbers: Vec<String> = (0..200).map(|_| number()).collect();
        for number in &numbers {
            let digits: Vec<u8> = digits_in(number).collect();
            assert_eq!(digits.len(), DIGITS, "{number}");
            assert!(digits.iter().all(|digit| (FIRST..=LAST).contains(digit)));
            assert_ne!(digits[0], digits[1], "{number}");
            assert!(is_allowed(&format!("yes {number}"), number));
        }
        let different: std::collections::HashSet<_> = numbers.iter().collect();
        assert!(different.len() > 25, "{}", different.len());
        // docs/SECURITY.md says how many there are.
        assert_eq!(super::numbers().len(), 31);
    }
}
