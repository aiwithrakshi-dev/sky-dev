//! The sounds that the model knows, and how else the same word may be said.
//!
//! The model was taught with the pronouncing dictionary of Carnegie Mellon
//! University. It writes a vowel with the stress behind it: `AA1` in "Jarvis"
//! is stressed, `AH0` is not.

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

/// What people say, or the model hears, instead of what is written: the sounds,
/// what may stand in their place, and how unlikely that is. Vowels are here
/// without their stress.
///
/// The Indian languages have one sound between v and w. Their t and d are made
/// at the teeth, like th without the air, and p, t and k have no air after them
/// either. Vowels without stress are weak in the English that the model knows.
#[rustfmt::skip]
const INSTEAD: [(&[Sound], &[Sound], u32); 38] = [
    (&["V"], &["W"], 2),
    (&["W"], &["V"], 2),
    (&["V"], &["B"], 5),
    (&["TH"], &["T"], 1),
    (&["T"], &["TH"], 5),
    (&["T"], &["D"], 4),
    (&["DH"], &["D"], 1),
    (&["D"], &["DH"], 5),
    (&["P"], &["B"], 4),
    (&["K"], &["G"], 4),
    (&["F"], &["P"], 5),
    (&["Z"], &["S"], 3),
    (&["S"], &["Z"], 4),
    (&["Z"], &["JH"], 4),
    (&["ZH"], &["SH"], 2),
    (&["S", "Y"], &["SH"], 3),
    (&["D", "Y"], &["JH"], 3),
    (&["R"], &["D"], 5),
    (&["AA", "R"], &["ER"], 3),
    (&["AA", "R"], &["AA"], 4),
    (&["AH", "R"], &["ER"], 2),
    (&["ER"], &["AH", "R"], 3),
    (&["ER"], &["AH"], 3),
    (&["AA"], &["AH"], 2),
    (&["AA"], &["AO"], 3),
    (&["AA"], &["AE"], 4),
    (&["AH"], &["AA"], 2),
    (&["AH"], &["AE"], 4),
    (&["AH"], &["IH"], 3),
    (&["IH"], &["IY"], 2),
    (&["IH"], &["AH"], 2),
    (&["IY"], &["IH"], 2),
    (&["EH"], &["EY"], 3),
    (&["EY"], &["EH"], 3),
    (&["EY"], &["IY"], 4),
    (&["UH"], &["UW"], 2),
    (&["OW"], &["AO"], 3),
    (&["AO"], &["OW"], 3),
];
/// How unlikely it is that a vowel has the other stress.
const OTHER_STRESS: u32 = 2;

/// One way to say something, and how unlikely it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Way {
    pub cost: u32,
    pub sounds: Vec<Sound>,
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

/// Puts the stress where it probably is: on the first long vowel that does not
/// end the word, or else on the first vowel.
pub(crate) fn with_stress(sounds: &[Sound]) -> Vec<Sound> {
    let vowels = || (0..sounds.len()).filter(|at| is_vowel(sounds[*at]));
    let strong = vowels()
        .filter(|at| at + 1 < sounds.len())
        .find(|at| !matches!(sounds[*at], "AH" | "IH" | "UH" | "EH"))
        .or_else(|| vowels().next());
    sounds
        .iter()
        .enumerate()
        .map(|(at, sound)| stressed(sound, Some(at) == strong))
        .collect()
}

/// The likeliest ways to say this, at most `most` of them, the best first.
pub(crate) fn variants(way: &Way, most: usize) -> Vec<Way> {
    let sounds = &way.sounds;
    // The best ways for the first sounds, for every number of them.
    let mut ways = vec![Vec::new(); sounds.len() + 1];
    ways[0].push(Way {
        cost: way.cost,
        sounds: Vec::new(),
    });
    for at in 0..sounds.len() {
        let so_far = std::mem::take(&mut ways[at]);
        let mut add = |length: usize, instead: &[Sound], cost: u32| {
            for way in &so_far {
                let mut sounds = way.sounds.clone();
                sounds.extend_from_slice(instead);
                ways[at + length].push(Way {
                    cost: way.cost + cost,
                    sounds,
                });
            }
        };
        let sound = sounds[at];
        let has_stress = !sound.ends_with('0');
        add(1, &[sound], 0);
        if is_vowel(sound) {
            add(1, &[stressed(sound, !has_stress)], OTHER_STRESS);
        }
        for (written, instead, cost) in INSTEAD {
            let here = sounds[at..].iter().map(|sound| bare(sound));
            if here.take(written.len()).eq(written.iter().copied()) {
                let instead: Vec<Sound> = instead
                    .iter()
                    .map(|sound| stressed(sound, has_stress))
                    .collect();
                add(written.len(), &instead, cost);
            }
        }
        for later in &mut ways[at + 1..] {
            keep_best(later, most);
        }
    }
    ways.pop().unwrap_or_default()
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
    let mut best: Vec<Way> = Vec::with_capacity(most.min(ways.len()));
    for way in ways.drain(..) {
        if best.len() == most {
            break;
        }
        if best.iter().all(|better| better.sounds != way.sounds) {
            best.push(way);
        }
    }
    *ways = best;
}
