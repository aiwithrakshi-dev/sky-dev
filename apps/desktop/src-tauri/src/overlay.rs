//! See-through windows, one over each display, that let clicks pass through.

use std::{
    collections::HashSet,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use sky_platform::OVERLAY_TITLE;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Wry,
};
use tokio::{sync::watch, time::timeout};

#[cfg(windows)]
use crate::panel;

const PAINT_TIMEOUT: Duration = Duration::from_secs(10);
/// Every overlay's label begins with this.
pub const LABEL: &str = "overlay-";
/// Windows takes one of our own that fills a display for a film or a game, and
/// then holds back what it has to say. One row of pixels less is enough.
const LESS_HIGH: u32 = if cfg!(windows) { 1 } else { 0 };

/// Counts the openings. What is left of one task may still be closing when the
/// next one draws, and two windows cannot have the same label.
static OPENED: AtomicU32 = AtomicU32::new(0);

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
    /// Where the agent acts, and what it explains.
    Agent,
    /// The square that Doctor looks for.
    Test,
}

/// Where every display is, in pixels. Changes when one is connected or set up
/// differently.
pub type Displays = Vec<(PhysicalPosition<i32>, PhysicalSize<u32>)>;

pub fn displays(app: &AppHandle) -> tauri::Result<Displays> {
    Ok(app
        .available_monitors()?
        .iter()
        .map(|monitor| (*monitor.position(), *monitor.size()))
        .collect())
}

/// Covers every display. Returns once all of them have drawn, or `None` if
/// that took too long.
pub async fn open(app: &AppHandle, kind: Kind) -> tauri::Result<Option<Vec<WebviewWindow>>> {
    let kind = match kind {
        Kind::Agent => "",
        Kind::Test => "test-",
    };
    let turn = OPENED.fetch_add(1, Ordering::Relaxed);
    let mut windows = Vec::new();
    for (index, (corner, size)) in displays(app)?.into_iter().enumerate() {
        let label = format!("{LABEL}{kind}{turn}-{index}");
        let window = drawn_on(app, label, OVERLAY_TITLE)?
            // Until it lets clicks through, it is in nobody's way.
            .inner_size(1.0, 1.0)
            .build()?;
        window.set_ignore_cursor_events(true)?;
        // Moving to a display with other scaling resizes the window, so the
        // size comes second.
        window.set_position(corner)?;
        window.set_size(PhysicalSize::new(
            size.width,
            size.height.saturating_sub(LESS_HIGH),
        ))?;
        windows.push(window);
    }

    let state = app.state::<Painted>();
    let mut painted = state.0.subscribe();
    let all_painted =
        painted.wait_for(|labels| windows.iter().all(|window| labels.contains(window.label())));
    let in_time = matches!(timeout(PAINT_TIMEOUT, all_painted).await, Ok(Ok(_)));
    state.0.send_modify(|labels| {
        labels.retain(|label| windows.iter().all(|window| window.label() != label));
    });
    if in_time {
        return Ok(Some(windows));
    }
    close(windows);
    Ok(None)
}

/// A window without a frame that is above everything, in no list of windows
/// and in none of our own pictures. It never takes the keyboard, not even when
/// it appears: hiding and showing it again would.
pub fn drawn_on<'a>(
    app: &'a AppHandle,
    label: String,
    title: &str,
) -> tauri::Result<WebviewWindowBuilder<'a, Wry, AppHandle>> {
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(title)
        .transparent(true)
        // Without this, some versions of Windows paint it white.
        .no_redirection_bitmap(true)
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
        .content_protected(true);
    // Otherwise Windows offers it when the user switches between windows.
    #[cfg(windows)]
    if let Some(bar) = app.get_webview_window(panel::LABEL) {
        return window.owner(&bar);
    }
    Ok(window)
}

pub fn close(windows: Vec<WebviewWindow>) {
    for window in windows {
        if let Err(error) = window.destroy() {
            tracing::error!(%error, "could not close a window over the screen");
        }
    }
}
