use crate::{Point, Result};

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

    /// Whether a click at this point would reach one of Sky-Dev's own windows,
    /// and not one that covers it. `None` if the system does not tell.
    fn ours_at(&self, _point: Point) -> Result<Option<bool>> {
        Ok(None)
    }

    /// Returns once the window has the keyboard.
    fn bring_to_front(&self, window: WindowId) -> Result<()>;

    /// Starts an installed app by the name the user sees. Returns before its
    /// window is there. `quietly` asks it to stay behind other windows, which
    /// not every app respects.
    fn open(&self, name: &str, quietly: bool) -> Result<()>;
}
