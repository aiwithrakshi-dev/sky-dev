//! See-through windows, one over each display, that let clicks pass through.

use std::{collections::HashSet, time::Duration};

use sky_platform::OVERLAY_TITLE;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::{sync::watch, time::timeout};

const PAINT_TIMEOUT: Duration = Duration::from_secs(10);

/// Labels of the overlays that have drawn themselves.
pub struct Painted(watch::Sender<HashSet<String>>);

impl Default for Painted {
    fn default() -> Self {
        Self(watch::Sender::new(HashSet::new()))
    }
}

/// Called by an overlay once its first picture is on the screen.
#[tauri::command]
pub fn overlay_painted(window: WebviewWindow, painted: State<'_, Painted>) {
    painted.0.send_modify(|labels| {
        labels.insert(window.label().to_owned());
    });
}

/// What an overlay shows. The page finds out from its label.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// Where the agent acts.
    Agent,
    /// The square that Doctor looks for.
    Test,
}

/// Covers every display. Returns once all of them have drawn, or `None` if
/// that took too long.
pub async fn open(app: &AppHandle, kind: Kind) -> tauri::Result<Option<Vec<WebviewWindow>>> {
    let label = match kind {
        Kind::Agent => "overlay",
        Kind::Test => "overlay-test",
    };
    let state = app.state::<Painted>();
    let painted = &state.0;
    painted.send_modify(HashSet::clear);

    let mut windows = Vec::new();
    for (index, monitor) in app.available_monitors()?.into_iter().enumerate() {
        let window = WebviewWindowBuilder::new(
            app,
            format!("{label}-{index}"),
            WebviewUrl::App("index.html".into()),
        )
        .title(OVERLAY_TITLE)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        // Windows leaves protected windows out of every capture. On macOS the
        // capture filter does it.
        .content_protected(true)
        .visible(false)
        .build()?;
        window.set_ignore_cursor_events(true)?;
        // Moving to a display with other scaling resizes the window, so the
        // size comes second.
        window.set_position(*monitor.position())?;
        window.set_size(*monitor.size())?;
        window.show()?;
        windows.push(window);
    }

    let mut labels = painted.subscribe();
    let all_painted = labels.wait_for(|labels| labels.len() == windows.len());
    if let Ok(Ok(_)) = timeout(PAINT_TIMEOUT, all_painted).await {
        return Ok(Some(windows));
    }
    close(windows);
    Ok(None)
}

pub fn close(windows: Vec<WebviewWindow>) {
    for window in windows {
        if let Err(error) = window.destroy() {
            tracing::error!(%error, "could not close an overlay");
        }
    }
}
