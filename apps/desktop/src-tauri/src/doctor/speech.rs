use std::{
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

use tauri::AppHandle;

use super::{CheckError, Item, Report};
use crate::{platform::System, voice};

/// Short enough to sit through, and long enough to tell that it was said.
const SENTENCE: &str = "This is Sky-Dev. If you can hear this, it can read its answers out to you.";
/// No voice says a sentence faster than this.
const TOO_QUICK: Duration = Duration::from_millis(500);

/// Says one sentence with the system's own voice. Nothing is sent anywhere.
pub async fn check(app: &AppHandle) -> Result<Report, CheckError> {
    // Otherwise Sky-Dev would listen to itself.
    voice::stop(app);
    let started = Instant::now();
    let said = System::run(app, |platform| {
        platform.speech.say(SENTENCE, "en", &AtomicBool::new(false))
    });
    said.await?;
    let took = started.elapsed();

    Ok(Report::new(
        vec![Item::new("Voice", took >= TOO_QUICK, describe(took))],
        "Sky-Dev said a sentence with your system's voice. If you did not hear it, check the volume and which loudspeaker your computer uses.",
        "The system's voice was done too quickly to have said anything. Check that a loudspeaker or headphones are connected and chosen in your sound settings, then try again.",
    ))
}

fn describe(took: Duration) -> String {
    format!("One sentence in {:.1} seconds", took.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_it_took_is_put_in_words() {
        assert_eq!(
            describe(Duration::from_millis(4321)),
            "One sentence in 4.3 seconds"
        );
    }
}
