//! From the letters of Devanagari and Kannada to sounds.
//!
//! In Unicode both scripts have the same letters at the same places, because
//! they come from the same old order. So one table does for both, and the
//! places are counted from the start of each script. A few letters exist in one
//! of them only.

use crate::{name::Script, sounds::Sound};

/// Vowels, from अ on. The signs for them after a consonant have the same order.
const VOWELS: [&[Sound]; 16] = [
    &["AH"],
    &["AA"],
    &["IH"],
    &["IY"],
    &["UH"],
    &["UW"],
    &["R", "IH"],
    &["L", "IH"],
    // Only in Devanagari, for English words: "bat" and "ball".
    &["AE"],
    &["EH"],
    &["EY"],
    &["AY"],
    &["AO"],
    &["OW"],
    &["OW"],
    &["AW"],
];
/// Consonants, from क on.
const CONSONANTS: [&[Sound]; 37] = [
    &["K"],
    &["K"],
    &["G"],
    &["G"],
    &["NG"],
    &["CH"],
    &["CH"],
    &["JH"],
    &["JH"],
    &["N"],
    &["T"],
    &["T"],
    &["D"],
    &["D"],
    &["N"],
    // These five are made at the teeth.
    &["T"],
    &["TH"],
    &["D"],
    &["D"],
    &["N"],
    &["N"],
    &["P"],
    &["F"],
    &["B"],
    &["B"],
    &["M"],
    &["Y"],
    &["R"],
    &["R"],
    &["L"],
    &["L"],
    &["L"],
    &["V"],
    &["SH"],
    &["SH"],
    &["S"],
    &["HH"],
];
/// Letters of Devanagari with a dot below, from क़ on.
const DOTTED: [&[Sound]; 8] = [
    &["K"],
    &["K"],
    &["G"],
    &["Z"],
    &["R"],
    &["R"],
    &["F"],
    &["Y"],
];

/// What follows a consonant.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    /// Nothing is written, which means a short "a".
    Unwritten,
    /// Nothing is said.
    Nothing,
    Vowel(&'static [Sound]),
}

/// A part of a word.
enum Part {
    Consonant(&'static [Sound], Then),
    Vowel(&'static [Sound]),
    /// A dot above: the sound of the nose that fits what follows.
    Nasal,
}

/// Which script a letter belongs to, if it is one of these two.
pub(crate) fn script_of(letter: char) -> Option<Script> {
    match u32::from(letter) {
        0x0900..=0x097F => Some(Script::Devanagari),
        0x0C80..=0x0CFF => Some(Script::Kannada),
        _ => None,
    }
}

/// Where a letter is in its script. Both begin at a multiple of this.
fn place(letter: char) -> u32 {
    u32::from(letter) % 0x80
}

/// The value of a digit of either script.
pub(crate) fn digit(letter: char) -> Option<u32> {
    let value = place(letter).checked_sub(0x66)?;
    (script_of(letter).is_some() && value < 10).then_some(value)
}

/// The sounds of a word, without stress. The second reading, if there is one,
/// has every short "a" that Hindi may leave out.
pub(crate) fn readings(word: &str, script: Script) -> Vec<Vec<Sound>> {
    let mut parts = parts(word);
    if script == Script::Kannada {
        return vec![spell(&parts, script)];
    }
    silence_end(&mut parts);
    let full = spell(&parts, script);
    silence_middle(&mut parts);
    let short = spell(&parts, script);
    if short == full {
        vec![short]
    } else {
        vec![short, full]
    }
}

fn parts(word: &str) -> Vec<Part> {
    let word = word
        // "gya" and "gna", though a "j" is written.
        .replace("ज्ञ", "ग्य")
        .replace("ಜ್ಞ", "ಗ್ನ")
        // Some keyboards write the long vowels of Kannada in pieces.
        .replace("\u{CC6}\u{CC2}", "\u{CCA}")
        .replace("\u{CCA}\u{CD5}", "\u{CCB}")
        .replace("\u{CC6}\u{CD5}", "\u{CC7}")
        .replace("\u{CC6}\u{CD6}", "\u{CC8}")
        .replace("\u{CBF}\u{CD5}", "\u{CC0}");
    let mut parts: Vec<Part> = Vec::new();
    for letter in word.chars() {
        let place = place(letter);
        // Every range below fits its table.
        let from = |table: &[&'static [Sound]], start: u32| table[(place - start) as usize];
        let vowel = match place {
            0x05..=0x14 => Some(from(&VOWELS, 0x05)),
            0x3E..=0x43 => Some(from(&VOWELS, 0x3D)),
            0x44 | 0x60 => Some(VOWELS[6]),
            0x45..=0x4C => Some(from(&VOWELS, 0x3D)),
            0x50 => Some(&["OW", "M"][..]),
            _ => None,
        };
        let is_kannada = script_of(letter) == Some(Script::Kannada);
        match (place, vowel) {
            // The vowels for after a consonant.
            (0x3E..=0x4C, Some(vowel)) => {
                if let Some(Part::Consonant(_, then)) = parts.last_mut() {
                    *then = Then::Vowel(vowel);
                }
            }
            (_, Some(vowel)) => parts.push(Part::Vowel(vowel)),
            (0x01 | 0x02, _) => parts.push(Part::Nasal),
            (0x15..=0x39, _) => {
                parts.push(Part::Consonant(from(&CONSONANTS, 0x15), Then::Unwritten));
            }
            // An "l" and an "n" that only old Kannada has.
            (0x5E, _) if is_kannada => parts.push(Part::Consonant(&["L"], Then::Unwritten)),
            (0x5D, _) if is_kannada => parts.push(Part::Consonant(&["N"], Then::Nothing)),
            (0x58..=0x5F, _) if !is_kannada => {
                parts.push(Part::Consonant(from(&DOTTED, 0x58), Then::Unwritten));
            }
            // The dot below, as a sign of its own.
            (0x3C, _) => {
                if let Some(Part::Consonant(sounds, _)) = parts.last_mut() {
                    *sounds = match *sounds {
                        ["JH"] => &["Z"],
                        ["D"] => &["R"],
                        other => other,
                    };
                }
            }
            (0x4D, _) => {
                if let Some(Part::Consonant(_, then)) = parts.last_mut() {
                    *then = Then::Nothing;
                }
            }
            // Signs for singing and praying.
            _ => {}
        }
    }
    parts
}

/// Hindi does not say the short "a" at the end of a word, except after two
/// consonants: "Aarav", but "Krishna".
fn silence_end(parts: &mut [Part]) {
    let after_two = matches!(
        parts,
        [.., Part::Consonant(_, Then::Nothing), Part::Consonant(..)]
    );
    if let [_, .., Part::Consonant(_, then @ Then::Unwritten)] = parts
        && !after_two
    {
        *then = Then::Nothing;
    }
}

/// Nor between two syllables that are complete without it: "sap(a)na".
fn silence_middle(parts: &mut [Part]) {
    for at in (1..parts.len().saturating_sub(1)).rev() {
        let before = !matches!(
            parts[at - 1],
            Part::Consonant(_, Then::Nothing) | Part::Nasal
        );
        let after = matches!(
            parts[at + 1],
            Part::Consonant(_, Then::Unwritten | Then::Vowel(_))
        );
        if let Part::Consonant(_, then @ Then::Unwritten) = &mut parts[at]
            && before
            && after
        {
            *then = Then::Nothing;
        }
    }
}

fn spell(parts: &[Part], script: Script) -> Vec<Sound> {
    let mut sounds: Vec<Sound> = Vec::new();
    for (at, part) in parts.iter().enumerate() {
        let next = match parts.get(at + 1) {
            Some(Part::Consonant(sounds, _)) => sounds.first().copied(),
            _ => None,
        };
        let (start, end): (&[Sound], &[Sound]) = match part {
            Part::Consonant(sounds, then) => {
                let end: &[Sound] = match then {
                    Then::Unwritten => &["AH"],
                    Then::Nothing => &[],
                    Then::Vowel(vowel) => vowel,
                };
                (sounds, end)
            }
            Part::Vowel(vowel) => (vowel, &[]),
            Part::Nasal => {
                let is_open = script == Script::Kannada || sounds.last() == Some(&"AH");
                let nose: &[Sound] = match next {
                    Some("P" | "F" | "B" | "M") => &["M"],
                    Some("K" | "G" | "NG") => &["NG"],
                    None if is_open => &["M"],
                    _ => &["N"],
                };
                (nose, &[])
            }
        };
        for sound in start.iter().chain(end) {
            let last = sounds.last().copied();
            // "Priya" has no more of a "y" than "Maria", and two of the same
            // are one sound.
            if (*sound == "Y" && matches!(last, Some("IH" | "IY"))) || last == Some(sound) {
                continue;
            }
            sounds.push(sound);
        }
    }
    // At the end of a word the short vowels sound like the long ones.
    match sounds.last_mut() {
        Some(last) if *last == "IH" => *last = "IY",
        Some(last) if *last == "UH" => *last = "UW",
        _ => {}
    }
    sounds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hindi_leaves_out_the_short_a_where_nobody_says_it() {
        for (word, spoken) in [
            ("जार्विस", &["JH AA R V IH S"][..]),
            ("शक्ति", &["SH AH K T IY"]),
            ("प्रिया", &["P R IH AA"]),
            // Said after two consonants.
            ("कृष्ण", &["K R IH SH N AH"]),
            ("आरव", &["AA R AH V"]),
            ("सपना", &["S AH P N AA", "S AH P AH N AA"]),
            ("चंद्रा", &["CH AH N D R AA"]),
            ("संजय", &["S AH N JH AH Y"]),
            ("गंगा", &["G AH NG G AA"]),
            ("अंबा", &["AH M B AA"]),
            ("ज़ीनत", &["Z IY N AH T"]),
            ("ज्ञान", &["G Y AA N"]),
            ("ॐ", &["OW M"]),
        ] {
            let found = readings(word, Script::Devanagari);
            let found: Vec<String> = found.iter().map(|sounds| sounds.join(" ")).collect();
            assert_eq!(found, spoken, "{word}");
        }
    }

    #[test]
    fn kannada_says_everything_that_is_written() {
        for (word, spoken) in [
            ("ಜಾರ್ವಿಸ್", "JH AA R V IH S"),
            ("ವೇದ", "V EY D AH"),
            ("ಲಕ್ಷ್ಮಿ", "L AH K SH M IY"),
            ("ಕಾವೇರಿ", "K AA V EY R IY"),
            ("ಅಂಬಾ", "AH M B AA"),
            ("ಗುರು", "G UH R UW"),
            ("ಜ್ಞಾನ", "G N AA N AH"),
            // The long "o" as two signs, the way some keyboards write it.
            ("ರೊ\u{CD5}ಹನ್", "R OW HH AH N"),
        ] {
            let found = readings(word, Script::Kannada);
            let found: Vec<String> = found.iter().map(|sounds| sounds.join(" ")).collect();
            assert_eq!(found, [spoken], "{word}");
        }
    }

    #[test]
    fn digits_of_both_scripts_are_known() {
        for (letter, value) in [
            ('०', Some(0)),
            ('९', Some(9)),
            ('೭', Some(7)),
            ('क', None),
            ('7', None),
        ] {
            assert_eq!(digit(letter), value, "{letter}");
        }
    }
}
