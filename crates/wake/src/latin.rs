//! From Latin letters to sounds, for words that no dictionary has.
//!
//! Those are mostly names, and here mostly Indian ones. They are spelled much
//! more regularly than English: a letter is nearly always the same sound.

use crate::sounds::{self, Sound};

/// What letters stand for, the longest groups first. Where it depends on what
/// comes before or after, [`read`] decides.
#[rustfmt::skip]
const GROUPS: [(&str, &[Sound]); 66] = [
    ("chh", &["CH"]), ("tch", &["CH"]), ("sch", &["SH"]), ("ksh", &["K", "SH"]),
    ("dge", &["JH"]), ("igh", &["AY"]), ("tth", &["T"]), ("ddh", &["D"]),
    ("bh", &["B"]), ("ch", &["CH"]), ("ck", &["K"]), ("dh", &["D"]), ("gh", &["G"]),
    ("jh", &["JH"]), ("jn", &["G", "Y"]), ("kh", &["K"]), ("ph", &["F"]), ("qu", &["K", "W"]),
    ("sh", &["SH"]), ("th", &["TH"]), ("wh", &["W"]), ("wr", &["R"]), ("zh", &["ZH"]),
    ("aa", &["AA"]), ("ae", &["EY"]), ("ai", &["AY"]), ("au", &["AO"]), ("ea", &["IY"]),
    ("ee", &["IY"]), ("ei", &["EY"]), ("eo", &["IY", "OW"]), ("eu", &["Y", "UW"]),
    ("ia", &["IY", "AH"]), ("ie", &["IY"]), ("ii", &["IY"]), ("io", &["IY", "OW"]),
    ("iu", &["IY", "AH"]), ("oa", &["OW"]), ("oe", &["OW"]), ("oh", &["OW"]), ("oi", &["OY"]),
    ("oo", &["UW"]), ("ou", &["AW"]), ("ua", &["UW", "AH"]), ("ue", &["UW", "EH"]),
    ("ui", &["UW", "IY"]), ("uo", &["UW", "OW"]), ("uu", &["UW"]),
    ("b", &["B"]), ("d", &["D"]), ("f", &["F"]), ("g", &["G"]), ("h", &["HH"]), ("j", &["JH"]),
    ("k", &["K"]), ("l", &["L"]), ("m", &["M"]), ("n", &["N"]), ("p", &["P"]), ("q", &["K"]),
    ("r", &["R"]), ("s", &["S"]), ("t", &["T"]), ("v", &["V"]), ("w", &["W"]), ("z", &["Z"]),
];

/// What the letters are called, for "KTM".
#[rustfmt::skip]
const NAMES: [&[Sound]; 26] = [
    &["EY"], &["B", "IY"], &["S", "IY"], &["D", "IY"], &["IY"], &["EH", "F"], &["JH", "IY"],
    &["EY", "CH"], &["AY"], &["JH", "EY"], &["K", "EY"], &["EH", "L"], &["EH", "M"],
    &["EH", "N"], &["OW"], &["P", "IY"], &["K", "Y", "UW"], &["AA", "R"], &["EH", "S"],
    &["T", "IY"], &["Y", "UW"], &["V", "IY"], &["D", "AH", "B", "AH", "L", "Y", "UW"],
    &["EH", "K", "S"], &["W", "AY"], &["Z", "IY"],
];

/// The sounds of a word in small letters from a to z, without stress. The
/// second reading, if there is one, takes the "e" at the end for silent.
pub(crate) fn readings(word: &str) -> Vec<Vec<Sound>> {
    if !word.contains(['a', 'e', 'i', 'o', 'u', 'y']) {
        let letters = word.bytes().filter(u8::is_ascii_lowercase);
        let names = letters.map(|letter| NAMES[usize::from(letter - b'a')]);
        return vec![names.collect::<Vec<_>>().concat()];
    }
    let mut readings = vec![read(word)];
    readings.extend(silent_e(word));
    readings
}

/// Reads "Blake" and "Clive" the English way: the "e" is silent and the vowel
/// before it is called by its name.
fn silent_e(word: &str) -> Option<Vec<Sound>> {
    let start = word.strip_suffix('e')?;
    let consonant = start.chars().next_back().filter(|last| !is_vowel(*last))?;
    let before = start.strip_suffix(consonant)?;
    let vowel = before.chars().next_back().filter(|last| is_vowel(*last))?;
    let begin = before.strip_suffix(vowel)?;
    let long: Sound = match vowel {
        'a' => "EY",
        'e' => "IY",
        'o' => "OW",
        'u' => "UW",
        _ => "AY",
    };
    let end: Sound = match consonant {
        'c' => "S",
        'g' => "JH",
        _ => read(consonant.encode_utf8(&mut [0; 4])).first().copied()?,
    };
    // Another vowel before it belongs to it: "Louise" is no "e" of this kind.
    if begin.ends_with(is_vowel) {
        return None;
    }
    let mut sounds = read(begin);
    sounds.extend([long, end]);
    Some(sounds)
}

fn read(word: &str) -> Vec<Sound> {
    let mut read: Vec<Sound> = Vec::new();
    let mut rest = word;
    while let Some(letter) = rest.chars().next() {
        let is_first = rest.len() == word.len();
        let after = &rest[letter.len_utf8()..];
        let next = after.chars().next();
        let later = after.chars().nth(1);
        let vowel_next = next.is_some_and(is_vowel);
        // One consonant and then a vowel: the syllable ends with this letter.
        let is_open = !vowel_next && next != Some('x') && later.is_some_and(is_vowel);
        let group = GROUPS
            .iter()
            .find(|(letters, _)| rest.starts_with(letters))
            .copied();
        let (length, found): (usize, &[Sound]) = match letter {
            // "Maya" and "Joyita", but "Sanjay" and "Joy".
            'a' | 'e' | 'o' if next == Some('y') && !later.is_some_and(is_vowel) => {
                (2, if letter == 'o' { &["OY"] } else { &["EY"] })
            }
            'a' if next == Some('w') && !later.is_some_and(is_vowel) => (2, &["AO"]),
            'e' if next == Some('w') && !later.is_some_and(is_vowel) => (2, &["Y", "UW"]),
            'o' if next == Some('w') => (2, &["OW"]),
            'a' if next == Some('h') && !later.is_some_and(is_vowel) => (2, &["AA"]),
            'e' if after == "h" => (2, &["EH"]),
            'y' if !vowel_next => (1, if next.is_none() { &["IY"] } else { &["IH"] }),
            // "Priya" has no more of a "y" than "Maria".
            'y' if read.last() == Some(&"IY") => (1, &[]),
            'y' => (1, &["Y"]),
            'x' => (1, if is_first { &["Z"] } else { &["K", "S"] }),
            'c' if group.is_none() => {
                let soft = matches!(next, Some('e' | 'i' | 'y'));
                (1, if soft { &["S"] } else { &["K"] })
            }
            // The "g" is only heard before a vowel: "Ganga", but "Singh".
            'n' if after == "gh" => (3, &["NG"]),
            'n' if next == Some('g') && !later.is_some_and(is_vowel) => (2, &["NG"]),
            'n' if matches!(next, Some('g' | 'k' | 'q' | 'x')) => (1, &["NG"]),
            'a' if group.is_none() => {
                let is_first = !read.iter().any(|sound| sounds::is_vowel(sound));
                let weak = next.is_none() || !is_first;
                (1, if weak { &["AH"] } else { &["AA"] })
            }
            'e' if group.is_none() => (
                1,
                if is_open || next.is_none() {
                    &["EY"]
                } else {
                    &["EH"]
                },
            ),
            'i' if group.is_none() => {
                let long = next.is_none() || vowel_next || after.starts_with('y');
                (1, if long { &["IY"] } else { &["IH"] })
            }
            'o' if group.is_none() => (1, &["OW"]),
            'u' if group.is_none() => (
                1,
                if next.is_none() || is_open {
                    &["UW"]
                } else {
                    &["UH"]
                },
            ),
            _ => group.map_or((letter.len_utf8(), &[][..]), |(letters, found)| {
                (letters.len(), found)
            }),
        };
        for sound in found {
            // Two of the same are one sound: "Munna".
            if read.last() != Some(sound) {
                read.push(sound);
            }
        }
        rest = &rest[length..];
    }
    read
}

fn is_vowel(letter: char) -> bool {
    matches!(letter, 'a' | 'e' | 'i' | 'o' | 'u')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_the_way_they_are_spelled() {
        for (word, spoken) in [
            ("ganesh", &["G AA N EH SH"][..]),
            ("raju", &["R AA JH UW"]),
            ("lakshmi", &["L AA K SH M IY"]),
            ("priya", &["P R IY AH"]),
            ("sanjay", &["S AA N JH EY"]),
            ("singh", &["S IH NG"]),
            ("ganga", &["G AA NG G AH"]),
            ("munna", &["M UH N AH"]),
            ("chhaya", &["CH AA Y AH"]),
            ("joy", &["JH OY"]),
            ("xavi", &["Z AA V IY"]),
            ("max", &["M AA K S"]),
            ("cyra", &["S IH R AH"]),
            // The "e" at the end may be silent.
            ("blake", &["B L AA K EY", "B L EY K"]),
            ("clive", &["K L IH V EY", "K L AY V"]),
            ("louise", &["L AW IH S EY"]),
            // Without a vowel, the letters are called by their names.
            ("ktm", &["K EY T IY EH M"]),
        ] {
            let found: Vec<String> = readings(word)
                .iter()
                .map(|sounds| sounds.join(" "))
                .collect();
            assert_eq!(found, spoken, "{word}");
        }
    }
}
