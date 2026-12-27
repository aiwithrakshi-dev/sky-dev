//! Where a guide goes on.
//!
//! What the user does in another app is their own business, so a guide does not
//! look at it. It follows them into another one only if the step before has led
//! there: a click on the taskbar, or a file that is opened by an app that takes
//! its time. In every other case it waits until they are back, or until they say
//! that it goes on where they are now.

use std::time::{Duration, Instant};

use sky_platform::{OpenWindow, WindowId};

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
    /// Since when no window has been in front: the system itself asks for
    /// something, or the card has the keyboard.
    hidden_since: Option<Instant>,
    /// The step is for going to another app, and that one may be on another
    /// desktop.
    switches: bool,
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

    /// Notes whether there is a window in front. As long as Windows asks for a
    /// permission there is none, and the app that waits for it cannot come up
    /// either, so that time does not count.
    pub fn sees_a_window(&mut self, is_there: bool) {
        if !is_there {
            self.hidden_since.get_or_insert_with(now);
        } else if let (Some(since), Some(done)) = (self.hidden_since.take(), self.done_at) {
            self.done_at = Some(done + now().saturating_duration_since(since.max(done)));
        }
    }

    /// A step begins. `switches` if it is for going to another app, as a click in
    /// the Dock is.
    pub fn begins_step(&mut self, switches: bool) {
        self.switches = switches;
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
            self.takes_in(front);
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

    /// Whether the window from before has closed, as far as the lists of windows
    /// tell. One without a title was never in any, so nothing is known of it.
    pub fn may_be_closed(&self, open_now: &[OpenWindow]) -> bool {
        let is_in = |here: &OpenWindow, windows: &[OpenWindow]| {
            windows.iter().any(|window| window.id == here.id)
        };
        self.windows
            .first()
            .is_some_and(|here| !is_in(here, &self.open) || !is_in(here, open_now))
    }

    /// The window from before, if it was listed and is not any more, and nothing
    /// explains that. Then it was closed, or the user has gone to another
    /// desktop: a swipe on a touchpad does that, no event tells of it, and no
    /// system lists the windows there.
    pub fn missing(&self, open_now: &[OpenWindow]) -> Option<WindowId> {
        let here = self.windows.first()?;
        let was_listed = self.open.iter().any(|open| open.id == here.id);
        let closes_by_itself = is_any(&here.app, START_MENUS) || is_any(&here.app, DIALOGS);
        let is_missing = was_listed && self.may_be_closed(open_now);
        (is_missing && !closes_by_itself && !self.switches).then_some(here.id)
    }

    /// Whether this may be where the guide was before a step led elsewhere.
    pub fn came_from(&self, front: &OpenWindow) -> bool {
        let is_it = |before: &OpenWindow| are_of_one_app(before, front);
        self.before.as_ref().is_some_and(is_it)
    }

    /// The step before has led to this window.
    pub fn takes_in(&mut self, front: &OpenWindow) {
        self.windows.push(front.clone());
        self.switches = false;
    }
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::*;

    fn window(id: u64, app: &str) -> OpenWindow {
        OpenWindow {
            id: WindowId(id),
            app: app.to_owned(),
            title: app.to_owned(),
        }
    }

    #[test]
    fn some_steps_lead_to_another_desktop() {
        let (mail, chat, browser) = (window(1, "Mail"), window(2, "Chat"), window(3, "Browser"));
        let mut here = Here::default();
        here.is_in(Some(mail.clone()), vec![mail.clone(), chat.clone()], 0);
        assert_eq!(here.missing(&[mail, chat.clone()]), None);
        // It was closed, or they have swiped.
        assert_eq!(here.missing(slice::from_ref(&chat)), Some(WindowId(1)));
        // A click in the Dock goes wherever the app is.
        here.begins_step(true);
        assert_eq!(here.missing(slice::from_ref(&chat)), None);
        // Whatever comes after that has nothing to do with it.
        here.step_is_over(Some(&browser));
        assert_eq!(here.missing(&[chat]), Some(WindowId(1)));
    }

    #[test]
    fn a_window_that_was_never_listed_may_be_closed() {
        let (question, finder) = (window(1, ""), window(2, "Finder"));
        let mut here = Here::default();
        here.is_in(Some(question.clone()), vec![finder.clone()], 0);
        assert!(here.may_be_closed(slice::from_ref(&finder)));
        assert_eq!(here.missing(slice::from_ref(&finder)), None);
        here.is_in(Some(question.clone()), vec![question.clone(), finder], 0);
        assert!(!here.may_be_closed(&[question]));
    }
}
