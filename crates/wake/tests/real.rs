//! The model itself, with real files.
//!
//! The second test needs recordings, so it is left out unless it is asked for:
//! `cargo test -p sky-wake --test real -- --ignored --nocapture`
//!
//! `SKY_WAKE_SPEECH` is a folder with them, and with a list of them in `list.tsv`. Each line
//! has a sound file with one channel of 16-bit samples at 16 kHz, the word to listen for,
//! and "yes" or "no" for whether somebody says it there. `.github/scripts/record-names.ps1`
//! and `record-names.sh` make both with the voices of the system.

// A crash is how a test fails.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    sync::Arc,
    time::{Duration, Instant},
};

use sky_voice::{Attention, Detector, Heard, RATE, Spotted, Spotter, Spotters};
use sky_wake::{Ear, People, Voiceprint, Wake, WakeError};

const MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/model");
/// The microphone hands out this much at a time: 20 ms.
const PIECE: usize = RATE as usize / 50;

/// Names of users are in all letters, and Sky-Dev is installed in their folder.
#[test]
fn the_model_is_found_in_a_folder_with_any_name() {
    let folder = env::temp_dir().join(format!("sky-wake-{}-हे-ಜಾರ್ವಿಸ್", process::id()));
    fs::create_dir_all(&folder).unwrap();
    for file in fs::read_dir(MODEL).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), folder.join(file.file_name())).unwrap();
    }
    let loaded = Wake::load(&folder).map(Arc::new);
    let spotter = loaded.map(|wake| {
        wake.listen_for(&["Hey Jarvis".to_owned()], Ear::Normal)
            .is_ok()
    });
    fs::remove_dir_all(&folder).unwrap();
    let works = cfg!(any(windows, target_os = "macos"));
    assert_eq!(spotter, works.then_some(true).ok_or(WakeError::WrongSystem));

    assert_eq!(
        Wake::load(Path::new("nowhere")).unwrap_err(),
        WakeError::Files
    );
}

/// The samples of a WAV file, which may have other parts before them.
fn samples(file: &Path) -> Vec<f32> {
    let bytes = fs::read(file).unwrap();
    let mut rest = &bytes[12..];
    loop {
        let size = u32::from_le_bytes(rest[4..8].try_into().unwrap()) as usize;
        if rest.starts_with(b"data") {
            let (samples, _) = rest[8..].as_chunks::<2>();
            let samples = samples.iter().map(|sample| i16::from_le_bytes(*sample));
            return samples.map(|sample| f32::from(sample) / 32768.0).collect();
        }
        rest = &rest[8 + size + size % 2..];
    }
}

/// Lets it hear this, with some quiet before and after.
fn hear(spotter: &mut dyn Spotter, sound: &[f32]) -> Option<Spotted> {
    let quiet = vec![0.0; RATE as usize];
    let all = [&quiet[..], sound, &quiet].concat();
    all.chunks(PIECE).find_map(|piece| spotter.hear(piece))
}

#[test]
#[ignore = "needs recordings"]
fn names_are_heard_in_real_speech() {
    let folder = PathBuf::from(env::var("SKY_WAKE_SPEECH").unwrap());
    let wake = Arc::new(Wake::load(Path::new(MODEL)).unwrap());
    let list = fs::read_to_string(folder.join("list.tsv")).unwrap();
    let (mut said, mut found, mut wrong) = (0, 0, 0);
    let (mut length, mut took) = (Duration::ZERO, Duration::ZERO);
    for line in list.lines().filter(|line| !line.is_empty()) {
        let [file, word, is_there] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("not a line of the list: {line}");
        };
        let is_there = is_there.trim() == "yes";
        let sound = samples(&folder.join(file));
        let mut spotter = wake.listen_for(&[word.to_owned()], Ear::Normal).unwrap();
        let start = Instant::now();
        let heard = hear(&mut *spotter, &sound);
        took += start.elapsed();
        length += Duration::from_secs_f32(sound.len() as f32 / RATE as f32 + 2.0);
        println!("{file}: \u{201c}{word}\u{201d} is there: {is_there}, heard: {heard:?}");
        said += usize::from(is_there);
        found += usize::from(is_there && heard.is_some());
        wrong += usize::from(!is_there && heard.is_some());
    }
    let load = took.as_secs_f32() / length.as_secs_f32();
    println!(
        "found {found} of {said}, {wrong} by mistake, {:.1} % of a processor",
        load * 100.0
    );
    assert!(said > 0);
    assert_eq!(wrong, 0);
    // Not every voice speaks clearly.
    assert!(found * 4 >= said * 3, "found only {found} of {said}");
    assert!(load < 0.5, "it needs {load} processors");
}

/// The files are called after the voices: "Zira-1.wav" and "en_IN-7.wav".
#[test]
#[ignore = "needs recordings"]
fn a_voice_is_known_again() {
    let folder = PathBuf::from(env::var("SKY_WAKE_SPEECH").unwrap());
    let people = People::load(Path::new(MODEL)).unwrap();
    let mut voices: std::collections::BTreeMap<String, Vec<Voiceprint>> = Default::default();
    let mut took = Duration::ZERO;
    for file in fs::read_dir(&folder).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let Some((who, _)) = name
            .strip_suffix(".wav")
            .and_then(|name| name.rsplit_once('-'))
        else {
            continue;
        };
        let sound = samples(&path);
        // Less says too little.
        if sound.len() < 2 * RATE as usize {
            continue;
        }
        let start = Instant::now();
        let print = people.hear(&sound).unwrap();
        took = took.max(start.elapsed());
        voices.entry(who.to_owned()).or_default().push(print);
    }
    assert!(voices.len() > 1);
    for (who, prints) in &voices {
        let Some((first, others)) = prints
            .split_first()
            .filter(|(_, others)| !others.is_empty())
        else {
            continue;
        };
        let theirs = Voiceprint::of_all(others).unwrap();
        let same = theirs.likeness(first);
        println!("{who}: {same:.2} like themselves");
        assert!(same > 0.5, "{who}");
        for (other, prints) in voices.iter().filter(|(other, _)| *other != who) {
            let likeness = theirs.likeness(&prints[0]);
            println!("{who}: {likeness:.2} like {other}");
            assert!(likeness < same, "{who} and {other}");
        }
    }
    println!("at most {} ms", took.as_millis());
    // Too short for anybody.
    assert!(people.hear(&[0.0; 4000]).is_none());
}

/// `SKY_WAKE_OTHERS` is a folder with speech in which nobody says the name.
#[test]
#[ignore = "needs recordings"]
fn a_name_is_hardly_ever_heard_in_other_speech() {
    let folder = PathBuf::from(env::var("SKY_WAKE_OTHERS").unwrap());
    let wake = Arc::new(Wake::load(Path::new(MODEL)).unwrap());
    let words = ["Jarvis", "Hey Jarvis", "open Jarvis"].map(str::to_owned);
    let (mut seconds, mut wrong, mut after_a_pause) = (0.0, 0, 0);
    for file in fs::read_dir(folder).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_none_or(|kind| kind != "wav") {
            continue;
        }
        let name = Some(wake.listen_for(&words, Ear::Normal).unwrap());
        let mut detector = Detector::new(Spotters { name, over: None });
        detector.attend(Attention::Name, true, &mut |_| {});
        let quiet = vec![0.0; RATE as usize * 3 / 2];
        let sound = [&quiet[..], &samples(&file), &quiet].concat();
        seconds += sound.len() as f32 / RATE as f32;
        for piece in sound.chunks(PIECE) {
            let mut was_called = false;
            detector.hear(piece, &mut |event| match event {
                Heard::By { after_quiet, .. } => after_a_pause += usize::from(after_quiet),
                Heard::Called(_) => was_called = true,
                _ => {}
            });
            if was_called {
                wrong += 1;
                detector.attend(Attention::Name, true, &mut |_| {});
            }
        }
    }
    let hours = seconds / 3600.0;
    println!("{wrong} by mistake in {hours:.2} hours, {after_a_pause} of them after a pause");
    assert!(after_a_pause as f32 / hours < 6.0);
}
