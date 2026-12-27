//! The sounds that the model knows, and what it hears instead of them.
//!
//! The model was taught with the pronouncing dictionary of Carnegie Mellon
//! University. It writes a vowel with the stress behind it: `AA1` in "Jarvis"
//! is stressed, `AH0` is not.
//!
//! People say a name in their own way, and the model has only learned English and
//! Chinese. So it listens for many ways at once, and the tables here say which
//! ones are likely. They were counted, not made up: the model wrote down what it
//! heard in two hours of sentences read aloud in Hindi and Kannada and in more
//! than an hour of lectures in English by speakers from India, and that was laid
//! beside what was said.

use std::collections::HashSet;

/// All sounds of English, as `tokens.txt` has them. The rest of that file is
/// for Chinese.
#[rustfmt::skip]
pub(crate) const ALL: [&str; 69] = [
    "AA0", "AA1", "AA2", "AE0", "AE1", "AE2", "AH0", "AH1", "AH2", "AO0", "AO1", "AO2",
    "AW0", "AW1", "AW2", "AY0", "AY1", "AY2", "B", "CH", "D", "DH", "EH0", "EH1", "EH2",
    "ER0", "ER1", "ER2", "EY0", "EY1", "EY2", "F", "G", "HH", "IH0", "IH1", "IH2", "IY0",
    "IY1", "IY2", "JH", "K", "L", "M", "N", "NG", "OW0", "OW1", "OW2", "OY0", "OY1", "OY2",
    "P", "R", "S", "SH", "T", "TH", "UH0", "UH1", "UH2", "UW0", "UW1", "UW2", "V", "W",
    "Y", "Z", "ZH",
];

/// One of [`ALL`], or one of them without the stress.
pub(crate) type Sound = &'static str;

/// A sound, then what the model hears for it and how unlikely that is, the
/// likeliest first. Two more is about a third as often. "" is nothing at all.
/// Vowels are here without their stress. What nobody heard often enough to count
/// stands for itself.
type Heard = (Sound, &'static [(Sound, u32)]);

/// English words, as people from India say them. From 23,138 sounds.
#[rustfmt::skip]
const ENGLISH: [Heard; 39] = [
    ("AA", &[("AA", 0), ("AH", 4), ("", 6), ("AO", 6)]),
    ("AE", &[("AE", 0), ("EH", 4), ("AH", 4), ("AA", 6), ("", 7)]),
    ("AH", &[("AH", 0), ("", 6), ("IH", 6)]),
    ("AO", &[("AO", 0), ("AA", 2), ("AH", 5), ("", 8)]),
    ("AW", &[("AW", 0), ("OW", 0), ("AA", 2), ("AH", 4), ("", 6)]),
    ("AY", &[("AY", 0), ("EY", 4), ("EH", 6), ("", 7)]),
    ("B", &[("B", 0), ("W", 5), ("M", 5), ("", 7)]),
    ("CH", &[("CH", 0), ("T", 2), ("JH", 3), ("", 6)]),
    ("D", &[("D", 0), ("", 4), ("T", 5), ("DH", 6)]),
    ("DH", &[("DH", 0), ("", 6)]),
    ("EH", &[("EH", 0), ("IH", 2), ("AH", 3), ("AE", 4), ("", 7)]),
    ("ER", &[("ER", 0), ("AH", 2), ("", 5), ("AA", 5)]),
    ("EY", &[("EY", 0), ("IH", 2), ("IY", 4), ("EH", 4), ("AH", 5), ("", 6)]),
    ("F", &[("F", 0), ("", 7)]),
    ("G", &[("G", 0), ("", 7)]),
    ("HH", &[("HH", 0), ("", 6)]),
    ("IH", &[("IH", 0), ("IY", 5), ("AH", 5), ("", 6)]),
    ("IY", &[("IY", 0), ("IH", 4), ("", 6)]),
    ("JH", &[("JH", 0), ("T", 3), ("D", 4), ("Z", 5), ("", 6)]),
    ("K", &[("K", 0), ("G", 4), ("", 7)]),
    ("L", &[("L", 0), ("", 5), ("N", 6)]),
    ("M", &[("M", 0), ("", 8)]),
    ("N", &[("N", 0), ("", 7)]),
    ("NG", &[("NG", 0), ("N", 5)]),
    ("OW", &[("OW", 0), ("AH", 3), ("AO", 3), ("", 5), ("AA", 5), ("UW", 5)]),
    ("OY", &[("OY", 0)]),
    ("P", &[("P", 0), ("B", 4), ("", 7)]),
    ("R", &[("R", 0), ("", 4), ("D", 4), ("T", 4), ("L", 5)]),
    ("S", &[("S", 0), ("Z", 5), ("", 7)]),
    ("SH", &[("SH", 0), ("S", 4), ("T", 6), ("", 8)]),
    ("T", &[("T", 0), ("D", 4), ("", 6)]),
    ("TH", &[("TH", 0), ("T", 0), ("", 4), ("D", 5)]),
    ("UH", &[("UH", 0), ("AO", 4), ("UW", 5), ("AH", 5), ("", 6)]),
    ("UW", &[("UW", 0), ("OW", 6), ("", 6)]),
    ("V", &[("V", 0), ("R", 6), ("W", 6), ("", 6)]),
    ("W", &[("W", 0), ("V", 5), ("R", 6), ("", 6)]),
    ("Y", &[("Y", 0), ("", 4)]),
    ("Z", &[("Z", 0), ("S", 3), ("", 6)]),
    ("ZH", &[("ZH", 0)]),
];
/// Words of Hindi and Kannada. From 18,613 sounds.
#[rustfmt::skip]
const INDIAN: [Heard; 39] = [
    ("AA", &[("AA", 0), ("AH", 1), ("AE", 2), ("AY", 2), ("", 4), ("AW", 5), ("ER", 5)]),
    ("AE", &[("AE", 0), ("EH", 4), ("AH", 4), ("AA", 6), ("", 7)]),
    ("AH", &[("AH", 0), ("ER", 3), ("EH", 4), ("AA", 4), ("", 4), ("AE", 5)]),
    ("AO", &[("AO", 0), ("AA", 2), ("AH", 5), ("", 8)]),
    ("AW", &[("AO", 0), ("AA", 2), ("OW", 2), ("AW", 6), ("", 6)]),
    ("AY", &[("EH", 0), ("EY", 0), ("AY", 1), ("AE", 1), ("IH", 2), ("IY", 2), ("AH", 3), ("", 4)]),
    ("B", &[("B", 0), ("P", 3), ("M", 5), ("W", 5), ("V", 5), ("", 6)]),
    ("CH", &[("T", 0), ("CH", 2), ("JH", 2), ("", 5)]),
    ("D", &[("D", 0), ("DH", 0), ("T", 3), ("", 5), ("L", 5)]),
    ("DH", &[("DH", 0), ("", 6)]),
    ("EH", &[("IH", 0), ("EY", 0), ("AH", 1), ("IY", 1), ("", 2), ("EH", 3)]),
    ("ER", &[("ER", 0), ("AH", 2), ("", 5), ("AA", 5)]),
    ("EY", &[("EY", 0), ("IH", 0), ("IY", 0), ("AH", 2), ("", 3), ("EH", 3)]),
    ("F", &[("F", 0), ("D", 3), ("", 3), ("B", 3), ("P", 3), ("V", 3), ("G", 4)]),
    ("G", &[("G", 0), ("", 4), ("K", 4), ("V", 5)]),
    ("HH", &[("HH", 0), ("", 3), ("L", 5)]),
    ("IH", &[("IH", 0), ("IY", 0), ("AH", 2), ("", 3), ("UW", 4)]),
    ("IY", &[("IY", 0), ("IH", 4), ("", 5), ("AH", 5), ("UW", 6)]),
    ("JH", &[("JH", 0), ("T", 3), ("Z", 3), ("D", 3), ("", 5)]),
    ("K", &[("K", 0), ("G", 3), ("", 5)]),
    ("L", &[("L", 0), ("R", 5), ("", 6), ("N", 6)]),
    ("M", &[("M", 0), ("N", 7), ("", 9)]),
    ("N", &[("N", 0), ("", 5), ("M", 5), ("NG", 6)]),
    ("NG", &[("NG", 0), ("N", 2), ("", 5), ("M", 5)]),
    ("OW", &[("OW", 0), ("AH", 1), ("AO", 1), ("UW", 2), ("", 3), ("AA", 3), ("UH", 4)]),
    ("OY", &[("OY", 0)]),
    ("P", &[("P", 0), ("B", 2), ("", 6)]),
    ("R", &[("R", 0), ("T", 1), ("D", 2), ("", 2), ("L", 3)]),
    ("S", &[("S", 0), ("Z", 2), ("", 7)]),
    ("SH", &[("SH", 0), ("S", 1), ("Z", 5), ("", 6)]),
    ("T", &[("T", 0), ("D", 2), ("DH", 4), ("", 5), ("TH", 5)]),
    ("TH", &[("T", 0), ("D", 5), ("", 6), ("DH", 6), ("TH", 10)]),
    ("UH", &[("UW", 0), ("AH", 0), ("UH", 2), ("", 2), ("OW", 2), ("IH", 4)]),
    ("UW", &[("UW", 0), ("", 3), ("AH", 3), ("OW", 4), ("AO", 5)]),
    ("V", &[("V", 0), ("W", 0), ("", 2), ("L", 3), ("R", 3), ("B", 3), ("M", 4)]),
    ("W", &[("W", 0), ("V", 5), ("R", 6), ("", 6)]),
    ("Y", &[("", 0), ("Y", 2), ("IY", 4)]),
    ("Z", &[("Z", 0), ("S", 3), ("", 6)]),
    ("ZH", &[("ZH", 0)]),
];

/// What a vowel may be that was written with Latin letters by somebody who hardly
/// ever thinks about that: the first "a" of "Raju" is long, and that of "Ganesh"
/// is short.
const SPELLED: [(Sound, Sound, u32); 8] = [
    ("AA", "AH", 1),
    ("AH", "AA", 1),
    ("EH", "EY", 1),
    ("EY", "EH", 1),
    ("IH", "IY", 1),
    ("IY", "IH", 2),
    ("UH", "UW", 0),
    ("UW", "UH", 2),
];

/// How unlikely it is that a word of the dictionary gets another stress.
const OTHER_STRESS: u32 = 5;

/// Whose words these are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tongue {
    English,
    Indian,
}

/// One way to say something, and how unlikely it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Way {
    pub cost: u32,
    pub sounds: Vec<Sound>,
}

/// Where in a word a vowel is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// No other vowel comes before it.
    First,
    Middle,
    /// It is the last sound.
    End,
}

/// The sound that has this name.
pub(crate) fn find(name: &str) -> Option<Sound> {
    ALL.into_iter().find(|sound| *sound == name)
}

/// The name of a sound without the stress.
fn bare(sound: Sound) -> Sound {
    sound.trim_end_matches(|digit: char| digit.is_ascii_digit())
}

pub(crate) fn is_vowel(sound: Sound) -> bool {
    ALL.iter()
        .any(|known| known.len() == 3 && bare(known) == bare(sound))
}

/// A vowel with stress, or without. Anything else stays as it is.
fn stressed(sound: Sound, stress: bool) -> Sound {
    let end = if stress { '1' } else { '0' };
    ALL.into_iter()
        .find(|known| known.strip_suffix(end) == Some(bare(sound)))
        .unwrap_or(sound)
}

/// How unlikely it is that the model hears a vowel without stress and with it, if no
/// dictionary says how it is stressed. It nearly always hears a full vowel as stressed,
/// wherever in the word that is. Only four of them can be weak.
fn stress_of(vowel: Sound, place: Place) -> [Option<u32>; 2] {
    match (vowel, place) {
        ("AH" | "ER", Place::First) => [Some(0), Some(1)],
        ("AH" | "ER", _) => [Some(0), Some(3)],
        ("IY", Place::End) => [Some(0), Some(1)],
        ("IY" | "IH", _) => [Some(1), Some(0)],
        _ => [None, Some(0)],
    }
}

/// How a word may be meant that was spelled in Latin letters.
pub(crate) fn spelled(sounds: &[Sound], cost: u32, most: usize) -> Vec<Way> {
    let start = Way {
        cost,
        sounds: Vec::new(),
    };
    sounds.iter().fold(vec![start], |ways, &sound| {
        let others = SPELLED.iter().filter(|(written, ..)| *written == sound);
        let others = others.map(|&(_, other, cost)| (other, cost));
        let choices: Vec<_> = [(sound, 0)].into_iter().chain(others).collect();
        extended(&ways, &choices, most)
    })
}

/// What the model hears when this is said: at most `most` ways, the best first.
pub(crate) fn heard(way: &Way, tongue: Tongue, most: usize) -> Vec<Way> {
    let table = match tongue {
        Tongue::English => &ENGLISH,
        Tongue::Indian => &INDIAN,
    };
    let first = way.sounds.iter().position(|sound| is_vowel(sound));
    let start = Way {
        cost: way.cost,
        sounds: Vec::new(),
    };
    let sounds = way.sounds.iter().enumerate();
    sounds.fold(vec![start], |ways, (at, &sound)| {
        let place = if Some(at) == first {
            Place::First
        } else if at + 1 == way.sounds.len() {
            Place::End
        } else {
            Place::Middle
        };
        let instead = table.iter().find(|(said, _)| *said == bare(sound));
        let choices: Vec<_> = instead
            .map_or(&[(sound, 0)][..], |(_, instead)| instead)
            .iter()
            .flat_map(|&(heard, cost)| {
                let stress = if !is_vowel(heard) {
                    return vec![(heard, cost)];
                } else if sound == bare(sound) {
                    stress_of(heard, place)
                } else if sound.ends_with('0') {
                    [Some(0), Some(OTHER_STRESS)]
                } else {
                    [Some(OTHER_STRESS), Some(0)]
                };
                let both = [false, true].into_iter().zip(stress);
                both.filter_map(|(stress, more)| Some((stressed(heard, stress), cost + more?)))
                    .collect()
            })
            .collect();
        extended(&ways, &choices, most)
    })
}

/// Each way with each of the choices for the next sound. Two of the same are one sound.
fn extended(ways: &[Way], choices: &[(Sound, u32)], most: usize) -> Vec<Way> {
    let mut next: Vec<Way> = ways
        .iter()
        .flat_map(|way| {
            choices.iter().map(|&(sound, cost)| {
                let mut sounds = way.sounds.clone();
                if !sound.is_empty() && sounds.last() != Some(&sound) {
                    sounds.push(sound);
                }
                Way {
                    cost: way.cost + cost,
                    sounds,
                }
            })
        })
        .collect();
    keep_best(&mut next, most);
    next
}

/// Puts words together: each way to say one with each way to say the other.
pub(crate) fn join(one: &[Way], other: &[Way], most: usize) -> Vec<Way> {
    let mut both: Vec<Way> = one
        .iter()
        .flat_map(|one| {
            other.iter().map(|other| Way {
                cost: one.cost + other.cost,
                sounds: [one.sounds.as_slice(), &other.sounds].concat(),
            })
        })
        .collect();
    keep_best(&mut both, most);
    both
}

/// Sorts ways, and drops those that are there already or one too many.
pub(crate) fn keep_best(ways: &mut Vec<Way>, most: usize) {
    ways.sort_by_key(|way| way.cost);
    let mut known = HashSet::new();
    ways.retain(|way| known.len() < most && known.insert(way.sounds.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(sounds: &str) -> Way {
        let sounds = sounds.split(' ').map(|sound| {
            let known = ALL.iter().copied().chain(TABLES.map(|(sound, _)| sound));
            known.into_iter().find(|known| *known == sound).unwrap()
        });
        Way {
            cost: 0,
            sounds: sounds.collect(),
        }
    }

    const TABLES: [Heard; 39] = INDIAN;

    fn written(ways: &[Way]) -> Vec<(u32, String)> {
        ways.iter()
            .map(|way| (way.cost, way.sounds.join(" ")))
            .collect()
    }

    #[test]
    fn the_tables_have_every_sound_and_nothing_else() {
        for table in [ENGLISH, INDIAN] {
            let mut said: Vec<&str> = table.iter().map(|(said, _)| *said).collect();
            for (said, instead) in table {
                assert!(ALL.iter().any(|known| bare(known) == said), "{said}");
                assert!(instead.iter().any(|(heard, _)| *heard == said), "{said}");
                assert!(instead.is_sorted_by_key(|(_, cost)| *cost), "{said}");
                assert_eq!(instead[0].1, 0, "{said}");
                for (heard, _) in instead {
                    let known = ALL.iter().any(|known| bare(known) == *heard);
                    assert!(known || heard.is_empty(), "{heard} for {said}");
                }
            }
            let mut all = ALL.map(bare).to_vec();
            all.dedup();
            said.sort_unstable();
            all.sort_unstable();
            assert_eq!(said, all);
        }
    }

    #[test]
    fn the_likeliest_way_comes_first_and_each_only_once() {
        for (sounds, tongue) in [
            ("HH EY1 JH AA1 R V AH0 S", Tongue::English),
            ("G AH N EY SH", Tongue::Indian),
        ] {
            let ways = heard(&way(sounds), tongue, 100);
            assert_eq!(ways.len(), 100);
            assert!(ways.is_sorted_by_key(|way| way.cost));
            assert_eq!(ways[0].cost, 0);
            let different: HashSet<_> = ways.iter().map(|way| &way.sounds).collect();
            assert_eq!(different.len(), ways.len());
            for sound in ways.iter().flat_map(|way| &way.sounds) {
                assert!(ALL.contains(sound), "{sound}");
            }
        }
    }

    #[test]
    fn a_dictionary_knows_the_stress_and_everybody_else_has_to_guess() {
        // As in "hey". Another stress is unlikely.
        let ways = written(&heard(&way("EY1"), Tongue::English, 4));
        let expected = [(0, "EY1"), (2, "IH1"), (4, "IY1"), (4, "EH1")];
        assert_eq!(ways, expected.map(|(cost, way)| (cost, way.to_owned())));
        // Full vowels are heard as stressed, and the weak ones may be either.
        let ways = written(&heard(&way("M AA M AH"), Tongue::Indian, 3));
        let expected = [(0, "M AA1 M AH0"), (1, "M AH0 M AH0"), (2, "M AH1 M AH0")];
        assert_eq!(ways, expected.map(|(cost, way)| (cost, way.to_owned())));
    }

    #[test]
    fn a_name_in_latin_letters_can_be_meant_in_several_ways() {
        let ways = written(&spelled(&way("G AA N EH SH").sounds, 0, 12));
        assert_eq!(ways.len(), 4);
        assert_eq!(ways[0], (0, "G AA N EH SH".to_owned()));
        // "Ganesh" as people say it.
        assert!(ways.contains(&(2, "G AH N EY SH".to_owned())), "{ways:?}");
        assert_eq!(
            spelled(&way("S").sounds, 5, 12),
            [Way {
                cost: 5,
                ..way("S")
            }]
        );
    }

    #[test]
    fn two_of_the_same_are_one_sound() {
        let ways = extended(&[way("S AA1")], &[("AA1", 0), ("S", 1), ("", 2)], 9);
        assert_eq!(
            written(&ways),
            [(0, "S AA1".to_owned()), (1, "S AA1 S".to_owned())]
        );
        let both = join(&[way("N EH1 K")], &[way("K AA1"), way("S")], 9);
        // Between two words both can be heard.
        assert_eq!(both[0].sounds.join(" "), "N EH1 K K AA1");
        assert_eq!(both.len(), 2);
    }
}
