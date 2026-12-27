use std::time::{Duration, Instant};

use sky_platform::Key;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tokio::{sync::mpsc, time::timeout};

use super::{CheckError, Item, Report};
use crate::platform::System;

const WAIT: Duration = Duration::from_secs(10);

/// Waits for the user to hold and release the shortcut. `press` does it for
/// them.
pub async fn check(
    app: &AppHandle,
    shortcut: &str,
    press: Option<Vec<Key>>,
) -> Result<Report, CheckError> {
    let (send, mut events) = mpsc::unbounded_channel();
    let registered = app
        .global_shortcut()
        .on_shortcut(shortcut, move |_, _, event| {
            // Nobody listens any more once the check is over.
            let _ = send.send(event.state());
        });
    if let Err(error) = registered {
        tracing::warn!(%error, shortcut, "could not register the shortcut");
        return Err(CheckError::Stopped(
            "Another app or the system already uses this shortcut. Choose a different one.",
        ));
    }

    let pressed = match press {
        Some(keys) => System::run(app, move |platform| platform.input.press_keys(&keys)).await,
        None => Ok(()),
    };
    let held = wait_for(&mut events).await;
    if let Err(error) = app.global_shortcut().unregister(shortcut) {
        tracing::error!(%error, "could not release the shortcut");
    }
    pressed?;

    let detail = held.map_or_else(
        || "Not noticed".to_owned(),
        |held| format!("Held for {} ms", held.as_millis()),
    );
    Ok(Report::new(
        vec![Item::new(shortcut, held.is_some(), detail)],
        "Sky-Dev noticed when you pressed the shortcut and when you let go.",
        "Sky-Dev did not notice the shortcut within ten seconds. Try again, or choose a different one.",
    ))
}

async fn wait_for(events: &mut mpsc::UnboundedReceiver<ShortcutState>) -> Option<Duration> {
    let mut start = None;
    while let Ok(Some(state)) = timeout(WAIT, events.recv()).await {
        match state {
            // Holding the keys down can report the press more than once.
            ShortcutState::Pressed => {
                start.get_or_insert_with(Instant::now);
            }
            ShortcutState::Released => return Some(start?.elapsed()),
        }
    }
    None
}
