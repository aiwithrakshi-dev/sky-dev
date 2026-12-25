//! This computer's screen, and how steps are shown on it.

use std::{sync::Arc, time::Duration};

use sky_core::{
    BackgroundHands, Desktop, Glance, Observation, Session, StepReport, leave_our_window,
    look_at_focus, look_at_pointer, look_at_screen, look_at_window,
};
use sky_platform::{PlatformError, Point, Result, WindowContents};
use tauri::AppHandle;
use tokio::time::sleep;

use super::{Task, marks};
use crate::{platform::System, preferences::ModeName};

/// So that the user can follow a preview.
const TIME_PER_STEP: Duration = Duration::from_millis(700);
/// Before a step that really happens.
const NOTICE: Duration = Duration::from_millis(150);
/// A click happens where the pointer was when the user had said so. Further
/// away than this, nobody knows which place they meant. In screen units.
const STILL: f64 = 12.0;

pub struct ScreenDesktop {
    app: AppHandle,
    mode: ModeName,
    session: Arc<Session>,
    background: Arc<BackgroundHands>,
}

impl ScreenDesktop {
    pub fn new(app: AppHandle, task: &Task) -> Self {
        Self {
            app,
            mode: task.mode,
            session: Arc::clone(&task.session),
            background: Arc::clone(&task.background),
        }
    }

    fn in_background(&self) -> bool {
        self.mode == ModeName::Background && self.background.in_background()
    }
}

#[async_trait::async_trait]
impl Desktop for ScreenDesktop {
    async fn observe(&self) -> Result<Observation> {
        if self.in_background() {
            let background = Arc::clone(&self.background);
            System::run(&self.app, move |platform| {
                look_at_window(platform, &background)
            })
            .await
        } else {
            System::run(&self.app, look_at_screen).await
        }
    }

    async fn what_is_at(&self, at: Point) -> Result<WindowContents> {
        System::run(&self.app, move |platform| {
            platform.accessibility.read_at(at)
        })
        .await
    }

    async fn point_out(&self, report: &StepReport) {
        // The user is looking at something else, and may have covered it.
        if self.in_background() {
            return;
        }
        let guides = self.mode == ModeName::Guide;
        let explains = report.deed.is_none();
        let is_typing = self.session.is_typing_to_us();
        // Where Sky-Dev clicks by itself, it clicks through the bar.
        let has_to_be_seen = guides || explains || self.mode == ModeName::Preview;
        marks::show(&self.app, report, has_to_be_seen && !is_typing).await;
        if guides && !explains && !is_typing {
            give_keyboard_back(&self.app).await;
        }
        // Whatever the user has to read stays on the screen.
        if guides || explains {
            return;
        }
        sleep(if self.mode == ModeName::Preview {
            TIME_PER_STEP
        } else {
            NOTICE
        })
        .await;
    }

    async fn glance(&self) -> Glance {
        marks::keep_up(&self.app).await
    }

    async fn wipe(&self) {
        marks::wipe(&self.app);
    }
}

/// After the user has used the bar, their keys go to the app that they work in
/// again.
pub async fn give_keyboard_back(app: &AppHandle) {
    if let Err(error) = System::run(app, leave_our_window).await {
        tracing::warn!(%error, "could not give the keyboard back");
    }
}

/// What a single step that was said is judged by. No pictures are taken and
/// nothing is drawn, so it takes a few milliseconds.
pub struct SpokenDesktop {
    app: AppHandle,
    /// The step will really happen.
    acts: bool,
    by: By,
}

pub enum By {
    /// The window in front, and the control in it that has the keyboard.
    Keyboard,
    /// What is under the pointer. It was here when the user had said it, if
    /// the system could tell.
    Pointer(Option<Point>),
}

impl SpokenDesktop {
    pub const fn new(app: AppHandle, acts: bool, by: By) -> Self {
        Self { app, acts, by }
    }
}

#[async_trait::async_trait]
impl Desktop for SpokenDesktop {
    async fn observe(&self) -> Result<Observation> {
        if let By::Pointer(then) = self.by {
            let now = System::run(&self.app, look_at_pointer).await?;
            let has_moved = then
                .zip(now.pointer)
                .is_some_and(|(then, now)| (now.x - then.x).hypot(now.y - then.y) > STILL);
            return if has_moved {
                Err(PlatformError::Interrupted)
            } else {
                Ok(now)
            };
        }
        let acts = self.acts;
        System::run(&self.app, move |platform| {
            // While the bar has the keyboard, no control behind it does, and
            // keys would go to the bar. A preview touches nothing, so it
            // judges by what there is.
            if acts {
                leave_our_window(platform)?;
            }
            Ok(look_at_focus(platform))
        })
        .await
    }

    async fn point_out(&self, _report: &StepReport) {}
}
