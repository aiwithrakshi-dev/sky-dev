use std::time::Instant;

use crate::{MouseButton, Point, Result};

/// Something the user did, anywhere on the computer. Which key it was is only
/// told for Escape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UserInput {
    /// Also sent again and again while a key is held.
    KeyDown {
        escape: bool,
        /// It is one of those that bring another app to the front, such as Alt
        /// and Tab.
        switches: bool,
    },
    KeyUp {
        escape: bool,
    },
    PointerMoved(Point),
    /// `button` is `None` for one that is neither the left nor the right.
    ButtonDown {
        button: Option<MouseButton>,
        at: Point,
    },
    ButtonUp {
        button: Option<MouseButton>,
        at: Point,
    },
    /// The mouse wheel. Two fingers on a touchpad mean the same, but Windows
    /// does not tell about them in every app.
    Wheel,
}

/// Whether [`UserEvent::in_our_window`] can be relied on for a click as well. A
/// Mac names the app that had the keyboard before it.
pub const KNOWS_WHERE_CLICKS_GO: bool = cfg!(windows);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UserEvent {
    pub input: UserInput,
    /// It went to one of Sky-Dev's own windows.
    pub in_our_window: bool,
    pub at: Instant,
}

pub trait Watch: Send + Sync {
    /// Reports what the user does until the result is dropped. Leaves out
    /// everything Sky-Dev does itself. `on_event` must return quickly: the
    /// system waits for it.
    fn start(&self, on_event: Box<dyn Fn(UserEvent) + Send>) -> Result<Box<dyn Watching>>;
}

/// Stops watching when dropped.
pub trait Watching: Send + Sync {}
