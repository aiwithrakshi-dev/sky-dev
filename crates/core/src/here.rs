//! Where a guide goes on.
//!
//! What the user does in another app is their own business, so a guide does not
//! look at it. It follows them into another one only if the step before has led
//! there: a click on the taskbar, or a file that is opened by an app that takes
//! its time. In every other case it waits until they are back, or until they say
//! that it goes on where they are now.

use std::time::{Duration, Instant};

use sky_platform::OpenWindow;

use crate::{
    Session,
    follow::are_of_one_app,
    gate::{START_MENUS, is_any},
    session::now,
};

/// How long an app may take to open after the step that opens it. What comes up
/// later has nothing to do with it.
const TIME_TO_OPEN: Duration = Duration::from_secs(20);
/// The same for a window that was open before, such as a browser that shows
/// another page. It only has to come to the front.
const TIME_TO_COME_UP: Duration = Duration::from_secs(3);

/// Programs of Windows that only ask something for another one: which app to open
/// a file with, or which printer to use.
const DIALOGS: &[&str] = &["openwith", "pickerhost", "printdialog"];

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
    /// Where the guide was before a step led to another app. That one may be no
    /// more than a dialog, such as the one for printing, and close.
    before: Option<OpenWindow>,
}

impl Here {
    pub fn windows(&self) -> &[OpenWindow] {
        &self.windows
    }

    /// The guide goes on in this window. `None` if nobody can tell.
    pub fn is_in(&mut self, front: Option<OpenWindow>, open: Vec<OpenWindow>, pauses: u64) {
        if let (Some(was), Some(is)) = (self.windows.first(), &front)
            && !are_of_one_app(was, is)
        {
            self.before = Some(was.clone());
        }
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

    /// Whether the window from before is not listed any more.
    pub fn is_gone(&self, open_now: &[OpenWindow]) -> bool {
        let is_in = |here: &OpenWindow, windows: &[OpenWindow]| {
            windows.iter().any(|window| window.id == here.id)
        };
        self.windows
            .first()
            .is_some_and(|here| is_in(here, &self.open) && !is_in(here, open_now))
    }

    /// The same if nothing else explains it than that the user has gone to
    /// another desktop: a swipe on a touchpad does that, no event tells of it,
    /// and no system lists the windows of another desktop.
    pub fn is_left_behind(&self, open_now: &[OpenWindow]) -> bool {
        let closes_by_itself =
            |here: &OpenWindow| is_any(&here.app, START_MENUS) || is_any(&here.app, DIALOGS);
        self.is_gone(open_now) && !self.windows.first().is_some_and(closes_by_itself)
    }

    /// Whether this may be where the guide was before a step led elsewhere.
    pub fn came_from(&self, front: &OpenWindow) -> bool {
        let is_it = |before: &OpenWindow| are_of_one_app(before, front);
        self.before.as_ref().is_some_and(is_it)
    }

    pub fn takes_in(&mut self, front: &OpenWindow) {
        self.windows.push(front.clone());
    }
}
