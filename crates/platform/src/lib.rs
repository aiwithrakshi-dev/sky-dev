//! What Sky-Dev needs from an operating system: capture, input, accessibility,
//! apps, permissions, a voice, and whether anybody can be there.
//! `sky-platform-windows` and `sky-platform-macos` implement these traits.
//!
//! **Screen units.** Positions use the coordinates the system itself uses for
//! the mouse: physical pixels on Windows, points on macOS.
//!
//! Every method may block, so call them away from the UI thread.

mod apps;
mod element;
mod error;
mod frame;
mod geometry;
mod key;
mod names;
mod pace;
mod permission;
mod privacy;
mod scene;
mod secrets;
mod watch;

use std::{sync::atomic::AtomicBool, time::Duration};

pub use apps::{Apps, Gesture, OpenWindow, Which, WindowId};
pub use element::{
    Element, ElementIds, Found, Hit, WindowContents, meant_by_a_click, place_to_click,
    places_to_look,
};
pub use error::{PlatformError, Result};
pub use frame::{Frame, FrameMap, fit_within};
pub use geometry::{Display, Point, Rect};
pub use key::{Key, KeyError, MouseButton, parse_keys};
pub use names::{app_in_words, app_known_as, app_name};
pub use pace::{set_speech_speed, speech_speed};
pub use permission::{Access, Permission, PermissionStatus};
pub use privacy::{HIDDEN, Sight, is_hidden, is_hidden_by_names, sees_one_app, set_sight};
pub use scene::{Layer, Part, Scene, Stage};
pub use secrets::{
    asks_for_a_code, is_password_manager, is_secret_field, names_a_secret, without_harmless_codes,
};
pub use watch::{KNOWS_WHERE_CLICKS_GO, UserEvent, UserInput, Watch, Watching};

/// Titles of the overlay, the command panel and the button that clears the
/// overlay. Capture leaves out windows with these titles that belong to
/// Sky-Dev.
pub const OVERLAY_TITLE: &str = "Sky-Dev Overlay";
pub const PANEL_TITLE: &str = "Ask Sky-Dev";
pub const MARKS_TITLE: &str = "Sky-Dev Marks";
/// The round agent.
pub const ORB_TITLE: &str = "Sky-Dev";

/// Marks every input event Sky-Dev sends, so it can be told apart from the
/// user's own.
pub const INPUT_TAG: i64 = 0x534B_5944;

pub trait Capture: Send + Sync {
    /// Every connected display.
    fn displays(&self) -> Result<Vec<Display>>;

    /// One picture of a display, at full resolution, without the overlay, the
    /// panel, the mouse pointer or the windows that must not be seen: see
    /// [`is_hidden`].
    fn capture(&self, display: &Display) -> Result<Frame>;

    /// One picture of a single window, even if others cover it. Refuses those
    /// that must not be seen.
    fn capture_window(&self, window: WindowId) -> Result<Frame>;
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

    /// How long ago anybody last used the computer, if the system knows of more
    /// than a [`Watch`] tells: a finger on the screen makes no click in every
    /// app. `None` if not, or if it was Sky-Dev itself.
    fn idle_for(&self) -> Option<Duration> {
        None
    }
}

pub trait Accessibility: Send + Sync {
    /// The controls of a window that can be seen. Never contains the value of a
    /// password field, or anything from a password manager.
    fn read(&self, which: Which) -> Result<WindowContents>;

    /// The same window with nothing in it but the control that has the
    /// keyboard, which is what a key press is judged by. A system that can ask
    /// for just that control answers much sooner than this does.
    fn read_focus(&self, which: Which) -> Result<WindowContents> {
        let mut contents = self.read(which)?;
        contents.elements.retain(|element| element.focused);
        Ok(contents)
    }

    /// The window at a point with nothing in it but the control there, which
    /// is what a click at that point is judged by: the nearest one that the
    /// user can use, or whatever else lies there. The numbers from the latest
    /// [`read`](Self::read) stay valid. Fails with
    /// [`PlatformError::OwnWindow`] if one of Sky-Dev's own is there.
    fn read_at(&self, point: Point) -> Result<WindowContents>;

    /// A control from the latest [`read`](Self::read), or one that was looked
    /// at by itself since, as it is right now. Its bounds are empty while it is
    /// scrolled out of view, if the system tells.
    fn check(&self, control: u32) -> Result<Element>;

    /// A place where a click would reach a control: its middle, or else one
    /// nearer to its ends. `None` if the user cannot see it: it may be scrolled
    /// away, or something may lie over it. What only one of Sky-Dev's own
    /// windows lies over can be seen, and so can what the system does not tell
    /// anything about.
    fn place_in_sight(&self, control: u32) -> Result<Option<Point>> {
        let bounds = self.check(control)?.bounds;
        Ok(bounds.has_size().then(|| bounds.center()))
    }

    /// These controls keep their numbers when another window is read, until
    /// this is called again.
    fn keep(&self, _controls: &[u32]) -> Result<()> {
        Ok(())
    }

    /// Whether what is typed now would go into a password field.
    fn typing_is_secret(&self) -> Result<bool>;

    /// Works without the pointer and the keyboard, and without bringing the
    /// window to the front. Fails with [`PlatformError::NeedsControl`] if the
    /// app does not offer it.
    fn perform(&self, control: u32, gesture: &Gesture) -> Result<()>;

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

/// How many samples a second [`Speech::voice`] makes.
pub const SPEECH_RATE: u32 = 24_000;

/// The voice that comes with the system.
pub trait Speech: Send + Sync {
    /// Turns a text into sound, one channel at [`SPEECH_RATE`], without playing it. English
    /// gets the voice chosen in the system's settings. Another `language`, such as "hi",
    /// gets a voice that knows it, or [`PlatformError::NoVoice`] if there is none. Setting
    /// `stop` ends it within a moment, and then it returns nothing. One text is taken at a
    /// time: a second call waits for the first.
    fn voice(&self, text: &str, language: &str, stop: &AtomicBool) -> Result<Vec<i16>>;
}

/// Whether somebody can be in front of the screen.
pub trait Presence: Send + Sync {
    /// The computer is locked, or another user has it. Whoever speaks then may not use what
    /// is open here. False if the system does not tell.
    fn is_locked(&self) -> bool;

    /// The displays are off, or a laptop without another one is closed. False if the system
    /// does not tell.
    fn is_dark(&self) -> bool;
}

/// One operating system's implementation.
pub struct Platform {
    pub capture: Box<dyn Capture>,
    pub input: Box<dyn Input>,
    pub accessibility: Box<dyn Accessibility>,
    pub apps: Box<dyn Apps>,
    pub permissions: Box<dyn Permissions>,
    pub watch: Box<dyn Watch>,
    pub speech: Box<dyn Speech>,
    pub presence: Box<dyn Presence>,
}
