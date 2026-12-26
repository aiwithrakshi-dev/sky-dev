//! Where a guide goes on.
//!
//! What the user does in another app is their own business, so a guide does not
//! look at it. It follows them into another one only if the step before has led
//! there: a click on the taskbar, or a file that is opened by an app that takes
//! its time. In every other case it waits until they are back, or until they say
//! that it goes on where they are now.

use std::time::{Duration, Instant};

use sky_platform::OpenWindow;

use crate::{Session, follow::are_of_one_app, session::now};

/// How long an app may take to open after the step that opens it. What comes up
/// later has nothing to do with it.
const TIME_TO_OPEN: Duration = Duration::from_secs(20);
/// The same for a window that was open before, such as a browser that shows
/// another page. It only has to come to the front.
const TIME_TO_COME_UP: Duration = Duration::from_secs(3);

#[derive(Debug, Default)]
pub(crate) struct Here {
    /// The one that was looked at last, and those that the step before has
    /// brought up since.
    windows: Vec<OpenWindow>,
    /// Every window that was open at the last look.
    open: Vec<OpenWindow>,
    /// How often the task had been paused then. Nobody knows what the user did
    /// during a pause.
    pauses: u64,
    /// When the last step was over.
    done_at: Option<Instant>,
    /// Since when they have been seen in another app.
    away_since: Option<Instant>,
}

impl Here {
    pub fn windows(&self) -> &[OpenWindow] {
        &self.windows
    }

    /// The guide goes on in this window. `None` if nobody can tell.
    pub fn is_in(&mut self, front: Option<OpenWindow>, open: Vec<OpenWindow>, pauses: u64) {
        self.windows = front.into_iter().collect();
        self.open = open;
        self.pauses = pauses;
        self.away_since = None;
    }

    /// Notes whether the user was just seen here, or in another app.
    pub fn was_seen(&mut self, is_here: bool) {
        self.away_since = (!is_here).then(|| self.away_since.unwrap_or_else(now));
    }

    /// Whether they had been in another app before this moment. What they did
    /// there has not led there.
    pub fn was_away_at(&self, at: Instant) -> bool {
        self.away_since.is_some_and(|since| since < at)
    }

    /// A step is over, and has led to this window if it is another one.
    pub fn step_is_over(&mut self, front: Option<&OpenWindow>) {
        self.done_at = Some(now());
        if let Some(front) = front
            && !self.knows(front)
        {
            self.windows.push(front.clone());
        }
    }

    /// Whether a window belongs to where the guide is. The first one that
    /// anybody can tell of does.
    pub fn knows(&mut self, front: &OpenWindow) -> bool {
        if self.windows.is_empty() {
            self.windows.push(front.clone());
        }
        self.windows
            .iter()
            .any(|known| are_of_one_app(known, front))
    }

    /// Whether another window may have come up because of the step before: soon
    /// after it, and without anything else that the user did.
    pub fn may_have_brought(&self, front: &OpenWindow, session: &Session) -> bool {
        let was_open = self.open.iter().any(|open| open.id == front.id);
        let limit = if was_open {
            TIME_TO_COME_UP
        } else {
            TIME_TO_OPEN
        };
        self.done_at.is_some_and(|done| now() < done + limit)
            && session.pauses() == self.pauses
            && !session.has_begun()
    }

    /// Whether the user has gone to another desktop. A swipe on a touchpad does
    /// that, and no event tells of it. But the app from before has left all of
    /// its windows there: no system lists those of another desktop.
    pub fn is_left_behind(&self, open_now: &[OpenWindow]) -> bool {
        let has_one = |here: &OpenWindow, windows: &[OpenWindow]| {
            windows.iter().any(|window| window.app == here.app)
        };
        self.windows
            .first()
            .is_some_and(|here| has_one(here, &self.open) && !has_one(here, open_now))
    }

    pub fn takes_in(&mut self, front: &OpenWindow) {
        self.windows.push(front.clone());
    }
}
