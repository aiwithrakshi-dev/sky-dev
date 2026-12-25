//! Speaks with the voice chosen in System Settings, through the `say`
//! program that comes with macOS.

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
    fn say(&self, text: &str, stop: &AtomicBool) -> Result<()> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let mut voice = Command::new(SAY)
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
