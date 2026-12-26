//! Speaks with the voice chosen in System Settings, or with one that knows another
//! language, through the `say` program that comes with macOS.

use std::{
    io::Write,
    process::{Child, Command, Stdio},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use sky_platform::{PlatformError, Result, Speech};

const SAY: &str = "/usr/bin/say";
/// Stopping takes at most this long.
const LOOK_AGAIN: Duration = Duration::from_millis(40);

#[derive(Default)]
pub struct SystemVoice {
    /// Held while something is being said.
    turn: Mutex<()>,
}

impl Speech for SystemVoice {
    fn say(&self, text: &str, language: &str, stop: &AtomicBool) -> Result<()> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let mut command = Command::new(SAY);
        // Every voice of a Mac knows some English.
        if language != "en" {
            command.args(["-v", &voice_for(language)?]);
        }
        let mut voice = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(no_voice)?;
        let said = follow(&mut voice, text, stop);
        if said.is_err() {
            hush(&mut voice);
        }
        said
    }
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
            "this Mac has no voice for this language. Add one in System Settings, under Accessibility, then Spoken Content"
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

/// Hands over the text and waits until it has been said, or `stop` is set.
fn follow(voice: &mut Child, text: &str, stop: &AtomicBool) -> Result<()> {
    // Through its input and not as an argument, so that nothing in the text
    // is taken for an option. It begins to speak when the input ends.
    if let Some(mut input) = voice.stdin.take() {
        input.write_all(text.as_bytes()).map_err(no_voice)?;
    }
    loop {
        match voice.try_wait().map_err(no_voice)? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => return Err(PlatformError::NoVoice(format!("say ended with {status}"))),
            None => {}
        }
        if stop.load(Ordering::Relaxed) {
            hush(voice);
            return Ok(());
        }
        thread::sleep(LOOK_AGAIN);
    }
}

/// Ends what is being said, in the middle of a word.
fn hush(voice: &mut Child) {
    // It may have ended by itself in this moment.
    let _ = voice.kill();
    let _ = voice.wait();
}

fn no_voice(error: std::io::Error) -> PlatformError {
    tracing::warn!(%error, "the system's voice failed");
    PlatformError::NoVoice(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::find;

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
