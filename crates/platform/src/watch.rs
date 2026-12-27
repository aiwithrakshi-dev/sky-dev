use std::time::Instant;

use crate::{Point, Result};

/// Something the user did, anywhere on the computer. Which key it was is only
/// told for Escape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UserInput {
    /// Also sent again and again while a key is held.
    KeyDown {
        escape: bool,
    },
    KeyUp {
        escape: bool,
    },
    PointerMoved(Point),
    /// A mouse button or the wheel.
    PointerUsed,
}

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
