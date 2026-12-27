use std::time::{Duration, Instant};

use sky_voice::{Echo, Heard, Microphone, Spotters, VoiceError};
use tauri::{AppHandle, Emitter};
use tokio::{sync::mpsc, time::timeout};

use super::{CheckError, Item, Report};
use crate::{settings_window, voice};

/// How long the check listens.
const LISTEN: Duration = Duration::from_secs(3);
/// Below this a voice is hard to tell from the room. See [`Heard::Level`].
const FAINT: f32 = 0.45;

/// Opens the microphone and says how loud it is. What it picks up is measured
/// and thrown away: nothing is kept, and nothing is sent.
pub(super) async fn check(app: &AppHandle) -> Result<Report, CheckError> {
    // Otherwise "testing, testing" would be taken for a request.
    voice::stop(app);
    if !voice::system_allows(app, || true).await {
        return Err(VoiceError::NotAllowed.into());
    }

    let (send, mut events) = mpsc::unbounded_channel();
    let microphone = tauri::async_runtime::spawn_blocking(move || {
        Microphone::open(Spotters::default(), Echo::default(), move |event| {
            // Nobody listens any more once the check is over.
            let _ = send.send(event);
        })
    })
    .await
    .map_err(|error| {
        tracing::error!(%error, "opening the microphone was interrupted");
        VoiceError::NoAnswer
    })??;

    let started = Instant::now();
    let mut loudest = 0.0_f32;
    while let Some(left) = LISTEN.checked_sub(started.elapsed()) {
        match timeout(left, events.recv()).await {
            Ok(Some(Heard::Level(level))) => loudest = loudest.max(level),
            Ok(Some(Heard::Failed(error))) => return Err(error.into()),
            Ok(Some(_)) => {}
            // The time is up, or the microphone closed.
            Ok(None) | Err(_) => break,
        }
    }
    let name = microphone.name().to_owned();
    drop(microphone);

    Ok(Report::new(
        vec![
            Item::new("Microphone", true, name),
            Item::new("Sound", loudest > 0.0, describe(loudest)),
        ],
        "Sky-Dev can hear this microphone. Nothing was recorded or sent.",
        "The microphone is on, but it gives no sound at all. Check that it is not muted, or choose another input device in your sound settings, then try again.",
    ))
}

/// How long the settings show how loud it is.
const SHOW: Duration = Duration::from_secs(5);

/// The names of the microphones that the user can choose from.
#[tauri::command]
pub async fn microphones() -> Vec<String> {
    let names = tauri::async_runtime::spawn_blocking(sky_voice::microphones);
    names.await.unwrap_or_default()
}

/// Shows for a while how loud it is. Nothing is kept, and nothing is sent.
#[tauri::command]
pub async fn hear_level(app: AppHandle) -> Result<(), String> {
    voice::stop(&app);
    if !voice::system_allows(&app, || true).await {
        return Err(VoiceError::NotAllowed.to_string());
    }
    let (own, (send, mut events)) = (app.clone(), mpsc::unbounded_channel());
    let microphone = tauri::async_runtime::spawn_blocking(move || {
        Microphone::open(
            Spotters::default(),
            Echo::default(),
            move |event| match event {
                Heard::Level(level) => {
                    let _ = own.emit_to(settings_window::LABEL, voice::LEVEL_IN_SETTINGS, level);
                }
                Heard::Failed(error) => {
                    let _ = send.send(error);
                }
                _ => {}
            },
        )
    })
    .await
    .map_err(|_| VoiceError::NoAnswer.to_string())?
    .map_err(|error| error.to_string())?;
    let failed = timeout(SHOW, events.recv()).await;
    drop(microphone);
    voice::listen_again(&app);
    match failed {
        Ok(Some(error)) => Err(error.to_string()),
        _ => Ok(()),
    }
}

fn describe(loudest: f32) -> String {
    let percent = (loudest * 100.0).round();
    if loudest <= 0.0 {
        "Complete silence".to_owned()
    } else if loudest < FAINT {
        format!(
            "Very quiet: {percent:.0}%. If you spoke, raise the input volume in your sound settings."
        )
    } else {
        format!("Loudest: {percent:.0}%")
    }
}

#[cfg(test)]
mod tests {
    use super::describe;

    #[test]
    fn the_loudness_is_put_in_words() {
        for (loudest, words) in [
            (0.0, "Complete silence"),
            (0.2, "Very quiet: 20%."),
            (0.449, "Very quiet: 45%."),
            (0.45, "Loudest: 45%"),
            (0.724, "Loudest: 72%"),
            (1.0, "Loudest: 100%"),
        ] {
            let described = describe(loudest);
            assert!(described.starts_with(words), "{loudest}: {described}");
        }
    }
}
