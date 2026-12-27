//! Keeps the agent's mouse away from Sky-Dev's own windows. Without this it
//! could press its own buttons, such as the one that gives permission.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use sky_core::{Hands, Move};
use sky_platform::{PlatformError, Point, Rect, Result};
use tauri::{AppHandle, Manager, WebviewWindow};
use tokio::time::sleep;

use crate::{orb, overlay, panel, platform::System, windows};

/// How long a window goes on letting clicks through after a step. The system
/// only decides who gets a click or a turn of the wheel when the app behind it
/// asks for it, and by then the step has been over for a moment.
const ON_ITS_WAY: Duration = Duration::from_millis(200);

/// How many steps need a window to let clicks through, by its label. One may begin
/// while the click of the one before it is still on its way.
static NEEDED: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

pub struct KeepsAside {
    pub app: AppHandle,
    pub hands: Arc<dyn Hands>,
}

impl KeepsAside {
    /// Whether the window of another app is in front at all of these points.
    /// If the system does not say, the answer is no.
    async fn others_in_front(&self, points: Vec<Point>) -> Result<bool> {
        System::run(&self.app, move |platform| {
            for point in points {
                if platform.apps.ours_at(point)? != Some(false) {
                    return Ok(false);
                }
            }
            Ok(true)
        })
        .await
    }

    /// Carries out a step, through the agent and its card if one of them is there now.
    async fn act_through_ours(&self, step: &Move) -> Result<()> {
        let points = match step {
            Move::Click { at, .. } | Move::Scroll { at: Some(at), .. } => vec![*at],
            Move::Drag { from, to } => vec![*from, *to],
            // The wheel turns what is under the pointer, wherever that is.
            Move::Scroll { at: None, .. } => {
                vec![System::run(&self.app, |platform| platform.input.pointer()).await?]
            }
            _ => Vec::new(),
        };
        // A click may go to another part of the control than was planned.
        let control = match step {
            Move::Click {
                element: Some(element),
                ..
            } => Some(element.bounds),
            _ => None,
        };
        let mut see_through = Vec::new();
        let mut near_ours = false;
        for (label, window) in self.app.webview_windows() {
            // The overlay always lets clicks through.
            if label.starts_with(overlay::LABEL) || !window.is_visible().unwrap_or(false) {
                continue;
            }
            let area = area(&window)?;
            let is_over_it = control.is_some_and(|control| control.within(&area).has_size());
            // The agent and its card are above everything, so they let clicks through.
            let is_above = [orb::LABEL, panel::LABEL].contains(&&*label);
            if points.iter().any(|point| area.contains(*point)) || is_over_it && is_above {
                if is_above {
                    see_through.push(SeeThrough::new(window)?);
                } else {
                    near_ours = true;
                }
            }
        }
        // The settings may be open behind the window that is meant.
        if near_ours && !self.others_in_front(points).await? {
            return Err(PlatformError::OwnWindow);
        }
        let result = self.hands.act(step).await;
        if !see_through.is_empty() {
            tauri::async_runtime::spawn(async move {
                sleep(ON_ITS_WAY).await;
                drop(see_through);
            });
        }
        result
    }
}

#[async_trait::async_trait]
impl Hands for KeepsAside {
    async fn act(&self, step: &Move) -> Result<()> {
        let result = self.act_through_ours(step).await;
        // The card comes up with the words of this very step, and after a yes the agent
        // flies back to its corner. If one of them has come between, nothing was clicked,
        // and the next look finds it there.
        if result == Err(PlatformError::OwnWindow) {
            return self.act_through_ours(step).await;
        }
        result
    }
}

fn area(window: &WebviewWindow) -> Result<Rect> {
    windows::area(window).map_err(|error| PlatformError::system("Finding our own windows", error))
}

/// Lets clicks through the agent and its card at one point, for as long as somebody keeps
/// what this returns. Whoever asks what is there sees what such a click would reach.
pub fn lets_through(app: &AppHandle, at: Point) -> Result<Vec<SeeThrough>> {
    let mut see_through = Vec::new();
    for label in [orb::LABEL, panel::LABEL] {
        let window = app.get_webview_window(label);
        let window = window.filter(|window| window.is_visible().unwrap_or(false));
        if let Some(window) = window
            && area(&window)?.contains(at)
        {
            see_through.push(SeeThrough::new(window)?);
        }
    }
    Ok(see_through)
}

/// Clicks go through a window to what is behind it, until the last of these
/// is dropped. Stopping the task in the middle of a step drops it as well.
pub struct SeeThrough(WebviewWindow);

impl SeeThrough {
    fn new(window: WebviewWindow) -> Result<Self> {
        let failed = |error| PlatformError::system("Letting a click through", error);
        let through = {
            let mut needed = needed();
            window.set_ignore_cursor_events(true).map_err(failed)?;
            *needed.entry(window.label().to_owned()).or_default() += 1;
            Self(window)
        };
        // The window answers this once it has made the change.
        through.0.is_visible().map_err(failed)?;
        Ok(through)
    }
}

impl Drop for SeeThrough {
    fn drop(&mut self) {
        let mut needed = needed();
        let left = needed.entry(self.0.label().to_owned()).or_default();
        *left = left.saturating_sub(1);
        if *left == 0
            && let Err(error) = self.0.set_ignore_cursor_events(false)
        {
            tracing::error!(%error, "a window no longer reacts to the mouse");
        }
    }
}

fn needed() -> MutexGuard<'static, BTreeMap<String, usize>> {
    NEEDED.lock().unwrap_or_else(PoisonError::into_inner)
}
