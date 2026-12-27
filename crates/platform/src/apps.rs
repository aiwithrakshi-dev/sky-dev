use crate::{Point, Rect, Result};

/// One window of another app. Never used again for a different window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenWindow {
    pub id: WindowId,
    pub app: String,
    pub title: String,
}

/// Which window to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// Whatever is in front.
    InFront,
    /// The front window that is not Sky-Dev's own. The user has just typed in
    /// ours, but means the one behind it.
    BehindOurs,
    /// This one, wherever it is.
    Window(WindowId),
}

/// What an app can be asked to do with a control, without the pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gesture {
    /// What a click does.
    Press,
    /// What a double click does.
    Open,
    ShowMenu,
    /// Adds text where typing would put it, or at the end.
    Insert(String),
    /// What the Enter key does.
    Confirm,
    /// By wheel steps. Positive is right and down.
    Scroll {
        right: i32,
        down: i32,
    },
}

/// Other apps and their windows.
pub trait Apps: Send + Sync {
    /// Windows with a title, front to back as far as the system tells.
    /// Leaves out Sky-Dev's own and those of password managers.
    fn windows(&self) -> Result<Vec<OpenWindow>>;

    /// Whether one of Sky-Dev's own windows has the keyboard.
    fn ours_in_front(&self) -> Result<bool>;

    /// The window that the user works in. `None` while they use one of
    /// Sky-Dev's own, or if there is none.
    fn front(&self) -> Result<Option<OpenWindow>> {
        if self.ours_in_front()? {
            return Ok(None);
        }
        Ok(self.windows()?.into_iter().next())
    }

    /// The window that the user worked in before they used one of Sky-Dev's
    /// own.
    fn behind_ours(&self) -> Result<Option<OpenWindow>> {
        Ok(self.windows()?.into_iter().next())
    }

    /// Whether a click at this point would reach one of Sky-Dev's own windows,
    /// and not one that covers it. `None` if the system does not tell.
    fn ours_at(&self, _point: Point) -> Result<Option<bool>> {
        Ok(None)
    }

    /// Keeps the agent and what belongs to it on the screen when the user hides the app: on
    /// a Mac, Command and H is meant for the settings. Call this once these windows are
    /// there.
    fn stay_when_hidden(&self) -> Result<()> {
        Ok(())
    }

    /// Puts Sky-Dev's drawings above everything else, also above a menu that
    /// was opened after them. Clicks go through them, so they are in nobody's
    /// way.
    fn lift_drawings(&self) -> Result<()> {
        Ok(())
    }

    /// The names of the apps that have a window open, also of those that must not
    /// be seen: the user chooses from them.
    fn open_apps(&self) -> Result<Vec<String>> {
        let mut apps: Vec<_> = self
            .windows()?
            .into_iter()
            .map(|window| window.app)
            .collect();
        apps.sort_unstable();
        apps.dedup();
        Ok(apps)
    }

    /// Whether a window is still open, only on another desktop than the one that
    /// can be seen. One that was closed is not.
    fn is_on_another_desktop(&self, _window: WindowId) -> Result<bool> {
        Ok(false)
    }

    /// Whether the next window behind the card is another one of Sky-Dev's own,
    /// such as the settings. Then that is where the user was before.
    fn ours_is_next(&self) -> Result<bool> {
        Ok(false)
    }

    /// Whether the window in front lies over everything that Sky-Dev can draw, as
    /// the Start menu of Windows does.
    fn front_hides_drawings(&self) -> Result<bool> {
        Ok(false)
    }

    /// Where the window in front is. `None` if nobody knows, or if it says that it
    /// is as large as the display: the Start menu does, and is smaller.
    fn front_area(&self) -> Result<Option<Rect>> {
        Ok(None)
    }

    /// Runs `show`, which shows one of Sky-Dev's own windows, and leaves the
    /// keyboard where it is. Call it on the thread that the window belongs to.
    fn without_the_keyboard(&self, show: &mut dyn FnMut()) {
        show();
    }

    /// Call right before one of Sky-Dev's own windows is to take the keyboard.
    /// Windows only lets the program do that which sent the latest input. The
    /// window library would press Alt for it, and nobody could tell that from
    /// the user.
    fn may_take_the_keyboard(&self) -> Result<()> {
        Ok(())
    }

    /// Gives the keyboard back to the window that the user worked in before they
    /// used one of Sky-Dev's own, or to the desktop. No window comes up that
    /// was put away. Does nothing if none of ours has the keyboard.
    fn leave_ours(&self) -> Result<()> {
        if !self.ours_in_front()? {
            return Ok(());
        }
        match self.windows()?.first() {
            Some(window) => self.bring_to_front(window.id),
            None => Ok(()),
        }
    }

    /// Returns once the window has the keyboard.
    fn bring_to_front(&self, window: WindowId) -> Result<()>;

    /// Starts an installed app by the name the user sees. Returns before its
    /// window is there. `quietly` asks it to stay behind other windows, which
    /// not every app respects.
    fn open(&self, name: &str, quietly: bool) -> Result<()>;
}
