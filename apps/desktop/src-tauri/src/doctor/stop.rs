use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use sky_core::{Reaction, TakeoverWatch};
use tauri::AppHandle;
use tokio::{sync::mpsc, time::timeout};

use super::{CheckError, Item, Report};
use crate::platform::System;

const WAIT: Duration = Duration::from_secs(15);
const LIMIT: Duration = Duration::from_millis(100);

/// Waits for Esc twice, then does what stopping a task does, and measures how
/// long that takes from the key press.
pub async fn check(app: &AppHandle) -> Result<Report, CheckError> {
    let (send, mut stops) = mpsc::unbounded_channel();
    let watching = System::run(app, move |platform| {
        let takeover = Mutex::new(TakeoverWatch::default());
        platform.watch.start(Box::new(move |event| {
            let reaction = takeover
                .lock()
                .ok()
                .and_then(|mut watch| watch.react(event));
            if reaction == Some(Reaction::Stop) {
                // Nobody listens any more once the check is over.
                let _ = send.send(event.at);
            }
        }))
    })
    .await?;

    let pressed = timeout(WAIT, stops.recv()).await.ok().flatten();
    let delay = match pressed {
        Some(at) => {
            System::run(app, |platform| platform.input.release_all()).await?;
            Some(Instant::now().duration_since(at))
        }
        None => None,
    };
    drop(watching);

    let detail = delay.map_or_else(
        || "Not noticed".to_owned(),
        |delay| format!("Stopped after {:.1} ms", delay.as_secs_f64() * 1000.0),
    );
    Ok(Report::new(
        vec![Item::new(
            "Esc twice",
            delay.is_some_and(|delay| delay < LIMIT),
            detail,
        )],
        "Pressing Esc twice stops Sky-Dev at once, whichever app you are in.",
        "Sky-Dev did not notice Esc twice in time. Press it twice within one second. On a Mac, also check the permissions above.",
    ))
}
