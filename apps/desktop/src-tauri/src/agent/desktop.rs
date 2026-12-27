//! This computer's screen, and how steps are shown on it.

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use sky_core::{
    BackgroundHands, Desktop, Glance, Observation, Pace, Secrets, Session, StepReport,
    leave_our_window, look_at_focus, look_at_pointer, look_at_screen, look_at_window,
};
use sky_platform::{Apps, OpenWindow, PlatformError, Point, Result, WindowContents, WindowId};
use tauri::{AppHandle, Manager};
use tokio::time::sleep;

use super::{Task, aside, marks};
use crate::{
    keyboard,
    models::Models,
    platform::System,
    preferences::{Choices, ModeName, Preferences},
};

/// So that the user can follow a preview.
const TIME_PER_STEP: Duration = Duration::from_millis(700);
/// Without the keyboard, the card has less to show in a guide. Whether it is in
/// the way can be told once it has got smaller.
const TIME_TO_FOLD: Duration = Duration::from_millis(120);
/// A click happens where the pointer was when the user had said so. Further
/// away than this, nobody knows which place they meant. In screen units.
const STILL: f64 = 12.0;

pub struct ScreenDesktop {
    app: AppHandle,
    mode: ModeName,
    session: Arc<Session>,
    background: Arc<BackgroundHands>,
    secrets: Arc<Secrets>,
    pace: Pace,
    /// The longer side of a picture, in pixels.
    picture_size: u32,
    /// Where the pictures are kept, if the user wants that.
    folder: Option<PathBuf>,
    looks: AtomicU32,
}

impl ScreenDesktop {
    pub fn new(app: AppHandle, task: &Task, choices: &Choices, folder: Option<PathBuf>) -> Self {
        Self {
            app,
            mode: task.mode,
            session: Arc::clone(&task.session),
            background: Arc::clone(&task.background),
            secrets: Arc::default(),
            pace: choices.pace,
            picture_size: choices.picture_size,
            folder,
            looks: AtomicU32::new(0),
        }
    }

    /// Exactly what the model gets, with everything black that it does not see.
    fn keep(&self, seen: &Observation) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let look = self.looks.fetch_add(1, Ordering::Relaxed) + 1;
        let pictures: Vec<_> = seen.shots.iter().map(|shot| shot.jpeg.clone()).collect();
        let app = self.app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            // The user may have switched it off since the task began, or have
            // deleted the history.
            let now = Preferences::load(&app.state::<Models>());
            if !now.is_ok_and(|now| now.choices.keeps_pictures) || !folder.exists() {
                return;
            }
            for (display, picture) in (1..).zip(pictures) {
                let file = folder.join(format!("look {look:03}, display {display}.jpg"));
                if let Err(error) = fs::write(file, picture) {
                    tracing::warn!(%error, "could not keep a picture");
                }
            }
        });
    }

    fn in_background(&self) -> bool {
        self.mode == ModeName::Background && self.background.in_background()
    }
}

#[async_trait::async_trait]
impl Desktop for ScreenDesktop {
    async fn observe(&self) -> Result<Observation> {
        let (secrets, size) = (Arc::clone(&self.secrets), self.picture_size);
        if self.in_background() {
            let background = Arc::clone(&self.background);
            let seen = System::run(&self.app, move |platform| {
                look_at_window(platform, &background, &secrets, size)
            })
            .await?;
            self.keep(&seen);
            return Ok(seen);
        }
        let seen = System::run(&self.app, move |platform| {
            look_at_screen(platform, &secrets, size)
        })
        .await?;
        self.keep(&seen);
        if let Some(window) = &seen.window {
            marks::looked_at(&self.app, window);
        }
        Ok(seen)
    }

    async fn what_is_at(&self, at: Point) -> Result<WindowContents> {
        what_is_at(&self.app, at).await
    }

    async fn what_is_below_ours(&self, at: Point) -> Result<WindowContents> {
        let _through = aside::lets_through(&self.app, at)?;
        self.what_is_at(at).await
    }

    async fn point_out(&self, report: &StepReport) {
        let guides = self.mode == ModeName::Guide;
        let explains = report.deed.is_none();
        // The user is looking at something else, and may have covered it. What
        // was explained before the step is about how it was then.
        if self.in_background() && !explains {
            marks::wipe(&self.app);
            return;
        }
        let is_typing = self.session.is_typing_to_us();
        let was_there = marks::add(&self.app, report);
        // First, because without the keyboard the card gets smaller. Whoever has
        // clicked into it since the step was shown is about to ask something.
        if guides && !explains && !is_typing && !was_there && give_keyboard_back(&self.app).await {
            sleep(TIME_TO_FOLD).await;
        }
        // Where Sky-Dev clicks by itself, it clicks through the agent.
        let has_to_be_seen = guides || explains || self.mode == ModeName::Preview;
        marks::show(&self.app, has_to_be_seen && !is_typing).await;
        // Whatever the user has to read stays on the screen.
        if guides || explains {
            return;
        }
        sleep(if self.mode == ModeName::Preview {
            TIME_PER_STEP
        } else {
            self.pace.notice()
        })
        .await;
    }

    async fn glance(&self) -> Glance {
        let moves_agent = !self.session.is_typing_to_us();
        marks::keep_up(&self.app, moves_agent, self.session.is_elsewhere()).await
    }

    async fn focus(&self) -> Option<WindowContents> {
        focus(&self.app).await
    }

    async fn behind_ours(&self) -> Option<OpenWindow> {
        System::run(&self.app, |platform| platform.apps.behind_ours())
            .await
            .inspect_err(|error| tracing::warn!(%error, "could not tell what is behind the card"))
            .ok()
            .flatten()
    }

    async fn open_windows(&self) -> Vec<OpenWindow> {
        System::run(&self.app, |platform| platform.apps.windows())
            .await
            .inspect_err(|error| tracing::warn!(%error, "could not list the windows"))
            .unwrap_or_default()
    }

    async fn is_on_another_desktop(&self, window: WindowId) -> bool {
        System::run(&self.app, move |platform| {
            platform.apps.is_on_another_desktop(window)
        })
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "could not tell which desktop a window is on");
            false
        })
    }

    async fn wipe(&self) {
        marks::wipe(&self.app);
    }
}

/// After the user has used the card, their keys go to the app that they work in
/// again. Returns whether one of our windows had the keyboard and has given it away. An
/// open menu keeps it.
pub async fn give_keyboard_back(app: &AppHandle) -> bool {
    if keyboard::belongs_to_a_menu() {
        return false;
    }
    let given = System::run(app, |platform| {
        let had_it = platform.apps.ours_in_front()?;
        leave_our_window(platform)?;
        Ok(had_it)
    });
    given.await.unwrap_or_else(|error| {
        tracing::warn!(%error, "could not give the keyboard back");
        false
    })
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
            let mut now = System::run(&self.app, look_at_pointer).await;
            // When it is called, the agent comes up over what they point at. The click goes
            // through it, and so does this look.
            if let (Err(PlatformError::OwnWindow), Some(at)) = (&now, then) {
                let _through = aside::lets_through(&self.app, at)?;
                now = System::run(&self.app, look_at_pointer).await;
            }
            let now = now?;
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
            find_the_app(&*platform.apps, acts)?;
            Ok(look_at_focus(platform))
        })
        .await
    }

    async fn what_is_at(&self, at: Point) -> Result<WindowContents> {
        what_is_at(&self.app, at).await
    }

    async fn what_is_below_ours(&self, at: Point) -> Result<WindowContents> {
        let _through = aside::lets_through(&self.app, at)?;
        self.what_is_at(at).await
    }

    async fn point_out(&self, _report: &StepReport) {}

    async fn focus(&self) -> Option<WindowContents> {
        focus(&self.app).await
    }
}

async fn what_is_at(app: &AppHandle, at: Point) -> Result<WindowContents> {
    System::run(app, move |platform| platform.accessibility.read_at(at)).await
}

/// What keys would reach now. While the card has the keyboard, no control behind it does.
async fn focus(app: &AppHandle) -> Option<WindowContents> {
    let looked = System::run(app, |platform| {
        leave_our_window(platform)?;
        Ok(look_at_focus(platform).window)
    });
    looked
        .await
        .inspect_err(|error| tracing::warn!(%error, "could not tell what has the keyboard"))
        .ok()
        .flatten()
}

/// Makes sure that keys go to the app that the user means. Whoever says "close the window"
/// in our settings does not mean the one behind them.
fn find_the_app(apps: &dyn Apps, acts: bool) -> Result<()> {
    // They may have clicked into the card since.
    if apps.ours_in_front()? && apps.ours_is_next()? {
        return Err(PlatformError::OwnWindow);
    }
    // While the card has the keyboard, no control behind it does, and keys would go to
    // the card. A preview touches nothing, so it judges by what there is.
    if acts {
        apps.leave_ours()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    /// Two windows of Sky-Dev and one of another app.
    #[derive(Default)]
    struct Windows {
        ours_in_front: bool,
        settings_are_next: bool,
        has_left: AtomicBool,
    }

    impl Apps for Windows {
        fn windows(&self) -> Result<Vec<OpenWindow>> {
            Ok(Vec::new())
        }

        fn ours_in_front(&self) -> Result<bool> {
            Ok(self.ours_in_front)
        }

        fn ours_is_next(&self) -> Result<bool> {
            Ok(self.settings_are_next)
        }

        fn leave_ours(&self) -> Result<()> {
            self.has_left.store(true, Ordering::Relaxed);
            Ok(())
        }

        fn bring_to_front(&self, _window: WindowId) -> Result<()> {
            Ok(())
        }

        fn open(&self, _name: &str, _quietly: bool) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_spoken_key_is_never_for_the_app_behind_the_settings() {
        // Who has the keyboard, and whether it is one of ours that comes below the card.
        for (name, ours_in_front, settings_are_next, reaches) in [
            ("in another app", false, false, true),
            ("in the card, over another app", true, false, true),
            (
                "in the settings, or in the card over them",
                true,
                true,
                false,
            ),
            ("in an app that is always on top", false, true, true),
        ] {
            for acts in [true, false] {
                let windows = Windows {
                    ours_in_front,
                    settings_are_next,
                    ..Windows::default()
                };
                let found = find_the_app(&windows, acts);
                let wanted = if reaches {
                    Ok(())
                } else {
                    Err(PlatformError::OwnWindow)
                };
                assert_eq!(found, wanted, "{name}");
                let has_left = windows.has_left.load(Ordering::Relaxed);
                assert_eq!(has_left, reaches && acts, "{name}");
            }
        }
    }
}
