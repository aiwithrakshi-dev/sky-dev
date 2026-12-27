//! The voice chosen in System Settings, or one that knows another language, through the
//! `say` program that comes with macOS. It makes a sound file, which Sky-Dev plays itself.

use std::{
    env, fs,
    io::{ErrorKind, Write},
    path::PathBuf,
    process::{self, Child, Command, Stdio},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use sky_platform::{PlatformError, Result, SPEECH_RATE, Speech, speech_speed};

/// About what the voices of a Mac say by themselves.
const WORDS_A_MINUTE: f32 = 175.0;
const SAY: &str = "/usr/bin/say";
/// Stopping takes at most this long.
const LOOK_AGAIN: Duration = Duration::from_millis(20);

#[derive(Default)]
pub struct SystemVoice {
    /// Held while a text becomes sound.
    turn: Mutex<()>,
}

impl Speech for SystemVoice {
    fn voice(&self, text: &str, language: &str, stop: &AtomicBool) -> Result<Vec<i16>> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if stop.load(Ordering::Relaxed) {
            return Ok(Vec::new());
        }
        let file = SoundFile::new();
        let mut command = Command::new(SAY);
        command
            .arg("-o")
            .arg(&file.0)
            .arg("--file-format=WAVE")
            .arg(format!("--data-format=LEI16@{SPEECH_RATE}"));
        // Every voice of a Mac knows some English.
        if language != "en" {
            command.args(["-v", &voice_for(language)?]);
        }
        // Without a number, each voice has its own usual speed.
        let speed = speech_speed();
        if (speed - 1.0).abs() > 0.01 {
            command.args(["-r", &(WORDS_A_MINUTE * speed).round().to_string()]);
        }
        let mut voice = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(no_voice)?;
        let is_done = follow(&mut voice, text, stop);
        if is_done != Ok(true) {
            hush(&mut voice);
        }
        if !is_done? {
            return Ok(Vec::new());
        }
        let file = fs::read(&file.0).map_err(no_voice)?;
        samples(&file).ok_or_else(|| {
            tracing::warn!(bytes = file.len(), "the system's voice made something else");
            PlatformError::broken_voice("macOS made a sound that Sky-Dev cannot read")
        })
    }
}

/// A file in the user's own folder for temporary files, which is gone after its sound was
/// read.
struct SoundFile(PathBuf);

impl SoundFile {
    fn new() -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sky-dev-voice-{}-{number}.wav", process::id());
        Self(env::temp_dir().join(name))
    }
}

impl Drop for SoundFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0)
            && error.kind() != ErrorKind::NotFound
        {
            tracing::warn!(%error, "could not delete what was said");
        }
    }
}

/// The samples in a WAV file, if they are what was asked for.
fn samples(file: &[u8]) -> Option<Vec<i16>> {
    let mut rest = file
        .strip_prefix(b"RIFF")?
        .get(4..)?
        .strip_prefix(b"WAVE")?;
    let mut is_ours = false;
    while let Some((head, inside)) = rest.split_first_chunk::<8>() {
        let [a, b, c, d, size @ ..] = *head;
        let size = u32::from_le_bytes(size) as usize;
        match &[a, b, c, d] {
            b"fmt " => {
                let number =
                    |at: usize| Some(u16::from_le_bytes([*inside.get(at)?, *inside.get(at + 1)?]));
                let rate = u32::from(number(4)?) | (u32::from(number(6)?) << 16);
                is_ours = (number(2)?, rate, number(14)?) == (1, SPEECH_RATE, 16);
            }
            b"data" => {
                let (samples, _) = inside.get(..size).unwrap_or(inside).as_chunks::<2>();
                let samples = samples.iter().map(|sample| i16::from_le_bytes(*sample));
                return is_ours.then(|| samples.collect());
            }
            _ => {}
        }
        // Every part begins at an even place.
        rest = inside.get(size + size % 2..)?;
    }
    None
}

/// The first voice on this Mac that knows a language.
fn voice_for(language: &str) -> Result<String> {
    let list = Command::new(SAY)
        .args(["-v", "?"])
        .stdin(Stdio::null())
        .output()
        .map_err(no_voice)?;
    let list = String::from_utf8_lossy(&list.stdout);
    find(&list, language).ok_or_else(|| {
        PlatformError::NoVoice(
            "this Mac has no voice for this language yet. Add one in System Settings, under Accessibility, then Spoken Content"
                .to_owned(),
        )
    })
}

/// Finds a voice in the list, where a line looks like this: `Lekha   hi_IN    # नमस्ते`.
/// A name may have spaces in it.
fn find(list: &str, language: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let voice = line.split('#').next()?.trim_end();
        let (name, place) = voice.rsplit_once(char::is_whitespace)?;
        let knows = place.split(['_', '-']).next() == Some(language);
        knows.then(|| name.trim().to_owned())
    })
}

/// Hands over the text and waits for the sound. `false` if `stop` was set before that.
fn follow(voice: &mut Child, text: &str, stop: &AtomicBool) -> Result<bool> {
    // Through its input and not as an argument, so that nothing in the text
    // is taken for an option. It begins when the input ends.
    if let Some(mut input) = voice.stdin.take() {
        input.write_all(text.as_bytes()).map_err(no_voice)?;
    }
    loop {
        match voice.try_wait().map_err(no_voice)? {
            Some(status) if status.success() => return Ok(true),
            Some(status) => {
                return Err(PlatformError::broken_voice(format!(
                    "the system's voice ended with {status}"
                )));
            }
            None => {}
        }
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        thread::sleep(LOOK_AGAIN);
    }
}

/// Ends it in the middle of a word.
fn hush(voice: &mut Child) {
    // It may have ended by itself in this moment.
    let _ = voice.kill();
    let _ = voice.wait();
}

fn no_voice(error: std::io::Error) -> PlatformError {
    tracing::warn!(%error, "the system's voice failed");
    PlatformError::broken_voice(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV file with these parts.
    fn wav(parts: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut file = b"RIFF\0\0\0\0WAVE".to_vec();
        for (name, inside) in parts {
            file.extend_from_slice(*name);
            file.extend_from_slice(&(inside.len() as u32).to_le_bytes());
            file.extend_from_slice(inside);
            file.resize(file.len().next_multiple_of(2), 0);
        }
        file
    }

    fn format(channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let mut format = 1_u16.to_le_bytes().to_vec();
        format.extend_from_slice(&channels.to_le_bytes());
        format.extend_from_slice(&rate.to_le_bytes());
        format.extend_from_slice(&[0; 6]);
        format.extend_from_slice(&bits.to_le_bytes());
        format
    }

    #[test]
    fn the_samples_of_a_sound_file_are_found() {
        let ours = format(1, SPEECH_RATE, 16);
        let sound: &[u8] = &[1, 0, 0xFE, 0xFF];
        let samples_of = |parts: &[(&[u8; 4], &[u8])]| samples(&wav(parts));
        assert_eq!(
            samples_of(&[(b"fmt ", &ours), (b"data", sound)]),
            Some(vec![1, -2])
        );
        // macOS fills up the beginning, so that the sound starts at a round place.
        let filled = samples_of(&[(b"fmt ", &ours), (b"FLLR", &[7; 5]), (b"data", sound)]);
        assert_eq!(filled, Some(vec![1, -2]));
        for other in [
            format(2, SPEECH_RATE, 16),
            format(1, 22_050, 16),
            format(1, SPEECH_RATE, 8),
        ] {
            assert_eq!(samples_of(&[(b"fmt ", &other), (b"data", sound)]), None);
        }
        assert_eq!(samples_of(&[(b"data", sound)]), None);
        assert_eq!(samples_of(&[(b"fmt ", &ours)]), None);
        assert_eq!(samples(b""), None);
        assert_eq!(samples(b"RIFF\0\0\0\0WAVEfmt \xFF\xFF\xFF\x7F"), None);
    }

    #[test]
    fn a_sentence_becomes_sound() {
        let voice = SystemVoice::default();
        let never = AtomicBool::new(false);
        let sound = voice.voice("This is a sentence.", "en", &never).unwrap();
        let seconds = sound.len() as f32 / SPEECH_RATE as f32;
        let loudest = sound.iter().map(|sample| sample.unsigned_abs()).max();
        assert!((0.4..8.0).contains(&seconds), "it took {seconds} s");
        assert!(loudest > Some(1000), "it was only {loudest:?} loud");

        let stopped = voice.voice("Nobody wants to hear this.", "en", &AtomicBool::new(true));
        assert_eq!(stopped, Ok(Vec::new()));
    }

    #[test]
    fn a_voice_is_found_by_its_language() {
        let list = "Albert              en_US    # Hello! My name is Albert.
Eddy (German (Germany)) de_DE    # Hallo! Ich heiße Eddy.
Lekha               hi_IN    # नमस्ते! मेरा नाम लेखा है।
Soumya              kn_IN    # ನಮಸ್ಕಾರ! ನನ್ನ ಹೆಸರು ಸೌಮ್ಯಾ.
";
        for (language, name) in [
            ("en", Some("Albert")),
            ("de", Some("Eddy (German (Germany))")),
            ("hi", Some("Lekha")),
            ("kn", Some("Soumya")),
            ("ta", None),
        ] {
            assert_eq!(find(list, language).as_deref(), name, "{language}");
        }
        assert_eq!(find("", "hi"), None);
    }
}
