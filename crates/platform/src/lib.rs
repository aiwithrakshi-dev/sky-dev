//! What Sky-Dev needs from an operating system: capture, input, accessibility
//! and permissions. `sky-platform-windows` and `sky-platform-macos` implement
//! these traits.
//!
//! **Screen units.** Positions use the coordinates the system itself uses for
//! the mouse: physical pixels on Windows, points on macOS.
//!
//! Every method may block, so call them away from the UI thread.

mod element;
mod error;
mod frame;
mod geometry;
mod key;
mod permission;

pub use element::{Element, ElementIds, Found, WindowContents};
pub use error::{PlatformError, Result};
pub use frame::{Frame, FrameMap, fit_within};
pub use geometry::{Display, Point, Rect};
pub use key::{Key, KeyError, MouseButton, parse_keys};
pub use permission::{Access, Permission, PermissionStatus};

/// Title of the overlay windows. Capture leaves out windows with this title
/// that belong to Sky-Dev.
pub const OVERLAY_TITLE: &str = "Sky-Dev Overlay";

/// Marks every input event Sky-Dev sends, so it can be told apart from the
/// user's own.
pub const INPUT_TAG: i64 = 0x534B_5944;

pub trait Capture: Send + Sync {
    /// Every connected display.
    fn displays(&self) -> Result<Vec<Display>>;

    /// One picture of a display, at full resolution, without the overlay or
    /// the mouse pointer.
    fn capture(&self, display: &Display) -> Result<Frame>;
}

pub trait Input: Send + Sync {
    fn pointer(&self) -> Result<Point>;
    /// Moves the pointer. Drags if a button is held.
    fn move_to(&self, to: Point) -> Result<()>;
    fn press_button(&self, button: MouseButton) -> Result<()>;
    fn release_button(&self, button: MouseButton) -> Result<()>;
    /// Clicks at the pointer. `count` is 2 for a double click.
    fn click(&self, button: MouseButton, count: u8) -> Result<()>;
    /// Scrolls by wheel steps. Positive is right and down.
    fn scroll(&self, right: i32, down: i32) -> Result<()>;
    /// Presses the keys in order, then releases them in reverse.
    fn press_keys(&self, keys: &[Key]) -> Result<()>;
    /// Types text, whatever the keyboard layout.
    fn type_text(&self, text: &str) -> Result<()>;
    /// Releases everything Sky-Dev is still holding down.
    fn release_all(&self) -> Result<()>;
}

pub trait Accessibility: Send + Sync {
    /// The controls of the window in front, cut off at about `token_budget`
    /// model tokens. Never contains the value of a password field.
    fn front_window(&self, token_budget: usize) -> Result<WindowContents>;

    /// Titles of open windows the system will not let Sky-Dev control.
    fn blocked_windows(&self) -> Result<Vec<String>>;
}

pub trait Permissions: Send + Sync {
    /// Every permission this system asks for.
    fn list(&self) -> Vec<PermissionStatus>;

    /// Shows the system's prompt, or the settings page if it was already
    /// answered.
    fn request(&self, permission: Permission) -> Result<()>;
}

/// One operating system's implementation.
pub struct Platform {
    pub capture: Box<dyn Capture>,
    pub input: Box<dyn Input>,
    pub accessibility: Box<dyn Accessibility>,
    pub permissions: Box<dyn Permissions>,
}
