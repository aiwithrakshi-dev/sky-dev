//! Notices when the user has done what a guide showed them.
//!
//! It knows where the mouse was pressed, that some key went down but never
//! which one, and what became of the control that was pointed out. A mistake
//! costs little: after a step that was taken for done too early, the model sees
//! in the next picture that it was not, and for a step that was not noticed
//! there is always the button "I did it".
//!
//! What happens in another app is not about the step. While one is in front,
//! nothing is over, so no picture is taken, unless the step itself has led
//! there.

use std::{
    mem,
    time::{Duration, Instant},
};

use sky_platform::{
    Element, KNOWS_WHERE_CLICKS_GO, Key, MouseButton, OpenWindow, Point, Rect, UserEvent,
    UserInput, WindowId,
};

use crate::{
    Move,
    gate::{START_MENUS, is_any},
};

/// After a click. By then the app has shown what came of it, and it was not the
/// first half of a double click.
const SETTLED: Duration = Duration::from_millis(700);
/// After typing, because people stop to think while they write. Also after
/// something else that has led somewhere else.
pub(crate) const THINKING: Duration = Duration::from_millis(2500);
/// After something else, while the step can still be done. Most likely the user
/// is on the way to it.
const DETOUR: Duration = Duration::from_secs(8);
/// Each time the same step is shown again, the wait after something else gets
/// longer, up to this many times.
const MOST_PATIENCE: u32 = 4;
/// Nobody holds a button for this long. The system did not tell that it was
/// let go.
const HELD_TOO_LONG: Duration = Duration::from_secs(10);
/// Whoever comes back from another app with a click has clicked at most this
/// long before that is noticed.
const COMING_BACK: Duration = Duration::from_secs(1);
/// How far from a spot without a control a click may be, in screen units. Also
/// how far something has to be dragged.
const REACH: f64 = 48.0;
/// How far from one click the next one may be to be in the same place.
const SAME_PLACE: f64 = 24.0;

/// Where a step is, beside its spot.
#[derive(Debug, Clone, Default)]
pub(crate) struct Surroundings {
    /// Where something is dragged from, if it is a control.
    pub from: Option<Rect>,
    /// The window in front when the step was planned, and the one that the
    /// spot is in.
    pub windows: Vec<OpenWindow>,
    /// Every window that is open, for a step that opens one.
    pub open: Vec<WindowId>,
}

/// What can be told about the screen without taking a picture of it.
#[derive(Debug, Clone, Default)]
pub struct Glance {
    /// The controls that are pointed out, as they are now. Those that are gone
    /// are missing.
    pub controls: Vec<Element>,
    /// The window in front that is not one of Sky-Dev's own.
    pub front: Option<OpenWindow>,
    /// When anybody last used the computer, if the system knows of more than
    /// the events tell: a finger on the screen makes no click in every app.
    pub last_input: Option<Instant>,
}

/// What shows that a step was done.
#[derive(Debug, Clone, PartialEq)]
enum Sign {
    Click {
        button: MouseButton,
        count: u8,
    },
    /// Begins somewhere in here.
    Drag(Rect),
    Scroll,
    /// `switches` if the keys are for going to another app.
    Keys {
        switches: bool,
    },
    Text,
    /// A window of this app is in front.
    App(String),
    /// The window with this title is in front.
    Window(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Followed {
    /// The step is done. This many of the events belong to it, and the rest
    /// may already be the next one.
    Did(usize),
    /// The user did something else and is quiet again, or what was pointed
    /// out is gone.
    Else,
}

/// Follows one step, from when it is shown until it is done.
#[derive(Debug)]
pub(crate) struct Follow {
    sign: Sign,
    /// The control that was pointed out, as it was last seen, for as long as it
    /// can be followed.
    control: Option<Element>,
    /// Whether it was looked at since the step is shown.
    looked: bool,
    /// Where a click has to be. `None` while the control is out of sight.
    area: Option<Rect>,
    /// How often this step was shown in a row.
    times: u32,
    /// What came before this is no detour.
    since: Instant,
    /// Since when the control has had the keyboard.
    focused: Option<Instant>,
    /// Since when it has been gone.
    gone: Option<Instant>,
    /// The windows that the step is in, and whether another one is in front.
    windows: Vec<OpenWindow>,
    place: Whereabouts,
    /// The windows that were open before the step, if it is to open one.
    open: Vec<WindowId>,
    /// When the user last went to another app, and when they were back.
    left: Option<Instant>,
    back: Option<Instant>,
    /// Its own keys may look like those for going to another app.
    holds_alt: bool,
    /// Fewer keys than this are no text: one may be Tab, on the way to the
    /// field.
    least_keys: usize,
    /// How many events belong to a click that completes the step. Kept,
    /// because the control may move or go away with the click.
    clicked: Option<usize>,
    /// Where that click was.
    clicked_in: Option<Rect>,
    /// When something without an event showed that it is done.
    seen: Option<Instant>,
    /// Whether the system tells of clicks on our own windows. The card may lie
    /// over the control, and then it is the card that gets the click.
    knows_where_clicks_go: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whereabouts {
    Here,
    /// In another window of the same app, such as a dialog that has opened, or
    /// in one that was not there before a step that opens something.
    OtherWindow,
    /// In another app. What they do there has nothing to do with the step.
    Away,
}

impl Follow {
    /// `at` is the spot that was pointed out, if the step has one, and `spots`
    /// says more about where it is. `times` says how often the same step was
    /// shown in a row, counting this one.
    pub fn new(
        step: &Move,
        at: Option<Point>,
        control: Option<&Element>,
        spots: Surroundings,
        times: u32,
        now: Instant,
    ) -> Self {
        let around = |at: Point| Rect::new(at.x - REACH, at.y - REACH, 2.0 * REACH, 2.0 * REACH);
        let sign = match step {
            Move::Click { button, count, .. } => Sign::Click {
                button: *button,
                count: *count,
            },
            Move::Drag { from, .. } => Sign::Drag(spots.from.unwrap_or(around(*from))),
            Move::Scroll { .. } => Sign::Scroll,
            Move::PressKeys(keys) => Sign::Keys {
                switches: switches_apps(keys),
            },
            Move::TypeText(_) => Sign::Text,
            Move::OpenApp(name) => Sign::App(name.clone()),
            Move::FocusWindow(title) => Sign::Window(title.clone()),
        };
        Self {
            sign,
            control: control.cloned(),
            looked: false,
            area: control.map(|control| control.bounds).or(at.map(around)),
            times,
            since: now,
            focused: control
                .is_some_and(|control| control.focused)
                .then_some(now),
            gone: None,
            windows: spots.windows,
            place: Whereabouts::Here,
            open: spots.open,
            left: None,
            back: None,
            holds_alt: matches!(
                step,
                Move::PressKeys(keys) if keys.contains(&Key::Alt) || keys.contains(&Key::Meta)
            ),
            least_keys: match step {
                Move::TypeText(text) if text.chars().count() == 1 => 1,
                _ => 2,
            },
            clicked: None,
            clicked_in: None,
            seen: None,
            knows_where_clicks_go: KNOWS_WHERE_CLICKS_GO,
        }
    }

    /// The step before has brought up this app, so this one can be done there as
    /// well. Another window of the app that the step is in is something else: it
    /// may be a dialog that nobody wanted.
    pub fn goes_on_in(&mut self, window: &OpenWindow) {
        let is_there = self.windows.iter().any(|known| known.id == window.id);
        let its_own = self.windows.first();
        if its_own.is_some_and(|its_own| !is_there && !are_of_one_app(its_own, window)) {
            self.windows.push(window.clone());
        }
    }

    /// Around the click that has completed the step, if one has. Whoever clicks
    /// there once more has no patience. Anywhere else a notification may lie over
    /// the control, and a click on that one is for another app.
    pub fn around_the_click(&self, last: &UserEvent) -> Option<Rect> {
        match (&self.sign, last.input) {
            (Sign::Click { .. }, UserInput::ButtonUp { at, .. }) => Some(Rect::new(
                at.x - SAME_PLACE,
                at.y - SAME_PLACE,
                2.0 * SAME_PLACE,
                2.0 * SAME_PLACE,
            )),
            _ => None,
        }
    }

    /// What came up during a step that opens something is usually on the way to
    /// it. This window is not: the user has been busy in it.
    pub fn was_led_astray(&mut self, front: &OpenWindow, now: Instant) {
        self.open.push(front.id);
        self.see_in_front(front, now);
    }

    /// Whether another app is in front, as far as was last seen.
    pub fn is_away(&self) -> bool {
        self.place == Whereabouts::Away
    }

    /// Whether the control that was pointed out is not there any more.
    pub fn is_lost(&self) -> bool {
        self.gone.is_some()
    }

    /// For a step that could only be shown once the user was in another app:
    /// whether they had done it before, and nothing else, and it has led them
    /// there.
    pub fn has_led_away(&mut self, input: &[UserEvent]) -> bool {
        let done = self.completed_by(input);
        let is_the_step = |event: &UserEvent| {
            matches!(
                event.input,
                UserInput::ButtonDown { at, .. }
                    if self.area.is_some_and(|area| area.contains(at))
            )
        };
        matches!(self.sign, Sign::Click { .. })
            && self.led_there(input, done)
            && input
                .iter()
                .filter(|event| begins_something(event))
                .all(is_the_step)
    }

    /// Whether the step is done and has led to the app in front, and only has to
    /// settle.
    pub fn is_settling(&mut self, input: &[UserEvent]) -> bool {
        let done = self.completed_by(input);
        done.is_some() && self.led_there(input, done)
    }

    /// What became of the control and the window. Call after
    /// [`look`](Self::look): a click is judged by where the control was before
    /// it.
    pub fn keep_up(&mut self, glance: &Glance, now: Instant) {
        if let Some(front) = &glance.front {
            self.see_in_front(front, now);
        }
        let Some(before) = &self.control else {
            return;
        };
        let found = glance
            .controls
            .iter()
            .find(|control| control.id == before.id);
        let Some(control) = found else {
            self.gone.get_or_insert(now);
            return;
        };
        self.gone = None;
        // The list of a window may have it in full, and a look at it by itself
        // only what of it is in sight. That did not scroll.
        let is_first = !mem::replace(&mut self.looked, true) && self.sign == Sign::Scroll;
        self.area = Some(control.bounds).filter(Rect::has_size);
        self.focused = control.focused.then(|| self.focused.unwrap_or(now));
        // Whether the user has done something to it shows once they are back.
        if self.is_away() {
            return;
        }
        if !is_first && self.shows_that_it_was_done(before, control) {
            self.seen = Some(now);
        }
        self.control = Some(control.clone());
    }

    fn see_in_front(&mut self, front: &OpenWindow, now: Instant) {
        // Whether it is the one that the step is to bring there.
        let has_come = match &self.sign {
            Sign::App(name) => Some(is_app(front, name)),
            Sign::Window(title) => Some(is_called(front, title)),
            _ => None,
        };
        if self.windows.is_empty() {
            self.windows.push(front.clone());
        }
        let is_one = |same: fn(&OpenWindow, &OpenWindow) -> bool| {
            self.windows.iter().any(|window| same(window, front))
        };
        let is_new = has_come.is_some() && !self.open.contains(&front.id);
        let place = if has_come == Some(true) || is_one(|window, front| window.id == front.id) {
            Whereabouts::Here
        } else if is_one(are_of_one_app) || is_new {
            Whereabouts::OtherWindow
        } else {
            Whereabouts::Away
        };
        if has_come == Some(true) {
            self.seen.get_or_insert(now);
        }
        let was_away = self.is_away();
        if place == Whereabouts::Away && !was_away {
            self.left = Some(now);
        } else if place != Whereabouts::Away && was_away {
            self.back = Some(now);
            // Only what brought them back may have been about this app.
            self.since = now.checked_sub(COMING_BACK).unwrap_or(now);
        }
        self.place = place;
    }

    /// Touchpads, touch screens and tools for dictation do things without a
    /// click or a key that anyone is told about. The control itself shows it.
    fn shows_that_it_was_done(&self, before: &Element, now: &Element) -> bool {
        match self.sign {
            Sign::Click {
                button: MouseButton::Left,
                count: 1,
            } => before.on != now.on || takes_text(now) && now.focused && !before.focused,
            // Whoever writes, pastes or dictates does it where the keyboard is.
            // Other fields change by themselves.
            Sign::Text => now.focused && before.value != now.value,
            // Something that is only covered stays where it is.
            Sign::Scroll => (before.bounds.x, before.bounds.y) != (now.bounds.x, now.bounds.y),
            _ => false,
        }
    }

    /// Judges what the user did since the last look at the screen.
    pub fn look(&mut self, input: &[UserEvent], now: Instant) -> Option<Followed> {
        let done = self.completed_by(input);
        if self.is_away() && !self.led_there(input, done) {
            return None;
        }
        let last = input.last();
        let quiet = last.map(|event| now.saturating_duration_since(event.at));
        // Nothing is over while a button is held.
        if last.is_some_and(|event| matches!(event.input, UserInput::ButtonDown { .. }))
            && quiet.is_some_and(|quiet| quiet < HELD_TOO_LONG)
        {
            return None;
        }

        if let Some(done) = done {
            // Whoever clicks on has finished typing, or has found what they
            // were scrolling for.
            let mut rest = input.iter().skip(done);
            let still_at_it = match self.sign {
                Sign::Text => !rest.any(|event| self.ends_typing(event)),
                Sign::Scroll => !rest.any(is_button_down),
                _ => false,
            };
            let wait = if still_at_it { THINKING } else { SETTLED };
            // Nothing from the other app is left for the next step.
            let used = done.max(self.before_they_were_back(input, Duration::ZERO));
            return quiet
                .is_none_or(|quiet| quiet >= wait)
                .then_some(Followed::Did(used));
        }
        if let Some(seen) = self.seen {
            let seen = self.back.map_or(seen, |back| seen.max(back));
            let quiet = quiet.unwrap_or(Duration::MAX);
            let wait = if [Sign::Text, Sign::Scroll].contains(&self.sign) {
                THINKING
            } else {
                SETTLED
            };
            let over = now.saturating_duration_since(seen).min(quiet) >= wait;
            // What came after it may already be the next step.
            let used = input.iter().take_while(|event| event.at <= seen).count();
            return over.then_some(Followed::Did(used));
        }

        let strays = || input.iter().filter(|event| self.is_something_else(event));
        // A spot without a control does not move along when the page does.
        let has_moved = self.control.is_none()
            && self.area.is_some()
            && strays().any(|event| event.input == UserInput::Wheel);
        // For a step that opens something, that is on the way.
        let has_led_away = self.place == Whereabouts::OtherWindow
            && !matches!(self.sign, Sign::App(_) | Sign::Window(_));
        let is_lost = self.gone.is_some() || has_moved || has_led_away;
        let patience = if is_lost { THINKING } else { DETOUR } * self.times.clamp(1, MOST_PATIENCE);
        let since = strays().next_back().map(|event| event.at).max(self.gone)?;
        (now.saturating_duration_since(since) >= patience
            && quiet.is_none_or(|quiet| quiet >= THINKING))
        .then_some(Followed::Else)
    }

    /// The screen was looked at and shows nothing new. Waits on, without
    /// looking again for the same reason.
    pub fn wait_on(&mut self, now: Instant) {
        self.since = now;
        self.clicked = None;
        if self.gone.take().is_some() {
            // The app has built it anew, and only the place is left of it.
            self.control = None;
        }
    }

    /// Whether the step itself has brought the other app to the front, as a
    /// click on the taskbar does, or Enter in the Start menu. Then nothing else
    /// was begun between the two.
    fn led_there(&self, input: &[UserEvent], done: Option<usize>) -> bool {
        let is_a_click = matches!(self.sign, Sign::Click { .. } | Sign::Drag(_));
        let is_for_that = self.sign == Sign::Keys { switches: true };
        let goes_on = |event: &UserEvent| match event.input {
            // Many people click a link twice.
            UserInput::ButtonDown { at, .. } => {
                self.clicked_in.is_some_and(|area| area.contains(at))
            }
            // The first letters for the Start menu.
            UserInput::KeyDown {
                switches: false, ..
            } => is_for_that,
            _ => false,
        };
        // On a Mac, people go to another app by writing its name, and nothing
        // else tells that they are not writing in this one.
        let begins = self.before_they_were_back(input, Duration::ZERO);
        let has_switched = |step: &[UserEvent]| {
            let mut own = step.iter().skip(begins);
            !is_a_click && !is_for_that && !self.holds_alt && own.any(switches)
        };
        // Nothing opens because somebody clicks into a text. If another app comes
        // up, they have clicked on what lay over it, such as a notification.
        let is_into_a_text = is_a_click && self.control.as_ref().is_some_and(takes_text);
        done.zip(self.left).is_some_and(|(done, left)| {
            let (step, after) = input.split_at(done.min(input.len()));
            !is_into_a_text
                && step.last().is_none_or(|last| last.at <= left)
                && !has_switched(step)
                && !after
                    .iter()
                    .take_while(|event| event.at <= left)
                    .any(|event| begins_something(event) && !goes_on(event))
        })
    }

    /// How many of the events are about what the user did in another app, if
    /// what they did this long before they were back was about this one.
    fn before_they_were_back(&self, input: &[UserEvent], early: Duration) -> usize {
        self.back.map_or(0, |back| {
            input
                .iter()
                .take_while(|event| event.at + early < back)
                .count()
        })
    }

    /// Which of the events can be about the step: not those from while another
    /// app was in front, wherever they were. `early` is how long before they
    /// were back it may have begun.
    fn in_this_app(&self, input: &[UserEvent], early: Duration) -> (usize, usize) {
        let end = match self.left {
            Some(left) if self.is_away() => {
                input.iter().take_while(|event| event.at <= left).count()
            }
            _ => input.len(),
        };
        (self.before_they_were_back(input, early).min(end), end)
    }

    /// How many of the events belong to the step, if they complete it.
    fn completed_by(&mut self, input: &[UserEvent]) -> Option<usize> {
        if let Sign::Click { button, count } = self.sign {
            // It may be the click that brings the app back to the front.
            let (start, end) = self.in_this_app(input, COMING_BACK);
            let clicked = input
                .get(start..end)
                .and_then(|input| self.clicked_by(input, button, count))
                .map(|clicked| start + clicked);
            if clicked.is_some() {
                self.clicked_in = self.area;
            }
            self.clicked = clicked
                .or(self.clicked)
                .filter(|clicked| *clicked <= input.len());
            return self.clicked.or_else(|| self.pressed_a_key(input));
        }
        // Taking hold of something brings its window to the front.
        let early = if matches!(self.sign, Sign::Drag(_)) {
            COMING_BACK
        } else {
            Duration::ZERO
        };
        let (elsewhere, end) = self.in_this_app(input, early);
        let input = input.get(elsewhere..end)?;
        let turns_or_presses = |event: &UserEvent| event.input == UserInput::Wheel || is_key(event);
        let done = match self.sign {
            Sign::Drag(from) => dragged(input, from, self.area),
            Sign::Scroll => run(input, turns_or_presses, is_button_down),
            Sign::Keys { switches: wanted } => run(
                input,
                |event| {
                    !event.in_our_window
                        && matches!(
                            event.input,
                            UserInput::KeyDown { switches, .. } if switches == wanted
                        )
                },
                is_button_down,
            ),
            Sign::Text => run(input, is_key, |event| self.ends_typing(event)).filter(|done| {
                let typed = input.iter().take(*done).filter(|event| is_key(event));
                typed.count() >= self.least_keys
            }),
            Sign::Click { .. } | Sign::App(_) | Sign::Window(_) => None,
        };
        done.map(|done| elsewhere + done)
    }

    fn clicked_by(&self, input: &[UserEvent], button: MouseButton, count: u8) -> Option<usize> {
        let area = self.area?;
        let mut clicks = 0;
        let mut down = false;
        for (index, event) in input.iter().enumerate() {
            let is_ours = self.knows_where_clicks_go && event.in_our_window;
            match event.input {
                UserInput::ButtonDown {
                    button: Some(pressed),
                    at,
                } if pressed == button && area.contains(at) && !is_ours => down = true,
                UserInput::ButtonDown { .. } => (down, clicks) = (false, 0),
                UserInput::ButtonUp { at, .. } if down => {
                    down = false;
                    // Let go somewhere else, a click does nothing.
                    clicks = if area.contains(at) { clicks + 1 } else { 0 };
                    if clicks == count {
                        return Some(index + 1);
                    }
                }
                // A spot without a control stays where it was when the page
                // moves, and something else is there by now.
                UserInput::Wheel
                    if self.control.is_none() && !event.in_our_window && event.at >= self.since =>
                {
                    return None;
                }
                _ => {}
            }
        }
        None
    }

    /// A click into the field itself is for correcting something in it.
    fn ends_typing(&self, event: &UserEvent) -> bool {
        matches!(
            event.input,
            UserInput::ButtonDown { at, .. }
                if !self.area.is_some_and(|area| area.contains(at))
        )
    }

    /// What Enter or the space bar do for people who use no mouse.
    fn pressed_a_key(&self, input: &[UserEvent]) -> Option<usize> {
        let focused = self.focused?;
        let since = self.back.map_or(focused, |back| focused.max(back));
        let first = input
            .iter()
            .position(|event| is_key(event) && event.at > since)?;
        Some(first + 1)
    }

    /// Whether this shows that the user is doing something else.
    fn is_something_else(&self, event: &UserEvent) -> bool {
        let counts = match event.input {
            // On the way to another app, or back.
            UserInput::KeyDown { switches: true, .. } => false,
            UserInput::KeyDown { .. } | UserInput::ButtonDown { .. } => true,
            // Looking for something that is still there.
            UserInput::Wheel => self.control.is_none() || self.gone.is_some(),
            UserInput::KeyUp { .. } | UserInput::ButtonUp { .. } | UserInput::PointerMoved(_) => {
                false
            }
        };
        counts && !event.in_our_window && event.at >= self.since
    }
}

/// Whether they may have done a step before it was shown: something fits it that
/// no other step has used. Controls also change by themselves, as when a tick at
/// "All" ticks the others.
pub(crate) fn may_have_done(step: &Move, control: &Element, input: &[UserEvent]) -> bool {
    input.iter().any(|event| match event.input {
        UserInput::ButtonDown { at, .. } => {
            !matches!(step, Move::Click { .. }) || control.bounds.contains(at)
        }
        _ => is_key(event),
    })
}

/// Whether a key may have led the user to another app: one that is for that, or
/// any after their last click.
pub(crate) fn may_have_left_by_a_key(input: &[UserEvent]) -> bool {
    let clicked = input.iter().rposition(is_button_down);
    let mut after = input.iter().skip(clicked.map_or(0, |click| click + 1));
    input.iter().any(switches)
        || after.any(|event| matches!(event.input, UserInput::KeyDown { .. }))
}

/// How many of the events were a step that turned out to be done before it was
/// shown. They must not count for the step after it.
pub(crate) fn used_by(step: &Move, control: &Element, input: &[UserEvent]) -> usize {
    match step {
        Move::TypeText(_) => run(input, is_key, is_button_down).unwrap_or(0),
        Move::Click { .. } => input
            .iter()
            .position(|event| {
                matches!(
                    event.input,
                    UserInput::ButtonUp { at, .. } if control.bounds.contains(at)
                )
            })
            .map_or(0, |released| released + 1),
        _ => 0,
    }
}

/// Whether a step does not have to be shown, because the user was faster than
/// the model: they have gone through a form with the Tab key, for example.
/// `planned` is the control as the model saw it. `None` if it saw another
/// state than the one that this step begins with.
pub(crate) fn is_done(step: &Move, planned: Option<&Element>, now: &Element) -> bool {
    match step {
        Move::Click {
            button: MouseButton::Left,
            count: 1,
            ..
        } => takes_text(now) && now.focused || planned.is_some_and(|before| before.on != now.on),
        Move::TypeText(_) => {
            now.value.is_some() && planned.is_some_and(|before| before.value != now.value)
        }
        _ => false,
    }
}

/// Clicking it is only for giving it the keyboard.
fn takes_text(element: &Element) -> bool {
    ["text field", "document"].contains(&element.role)
}

/// Escape gets people out of things. It types and scrolls nothing, and neither
/// does going to another app.
fn is_key(event: &UserEvent) -> bool {
    !event.in_our_window
        && event.input
            == UserInput::KeyDown {
                escape: false,
                switches: false,
            }
}

fn begins_something(event: &UserEvent) -> bool {
    matches!(
        event.input,
        UserInput::KeyDown { .. } | UserInput::ButtonDown { .. } | UserInput::Wheel
    )
}

fn switches(event: &UserEvent) -> bool {
    matches!(event.input, UserInput::KeyDown { switches: true, .. })
}

fn is_button_down(event: &UserEvent) -> bool {
    matches!(event.input, UserInput::ButtonDown { .. })
}

/// Whether keys are for going to another app, as the systems tell about them in
/// [`UserInput::KeyDown`].
pub(crate) fn switches_apps(keys: &[Key]) -> bool {
    let tab = keys.contains(&Key::Tab);
    if cfg!(target_os = "macos") {
        // Also Spotlight, and another space.
        let space = keys.contains(&Key::Space);
        let arrow = [Key::Left, Key::Right, Key::Up, Key::Down]
            .iter()
            .any(|key| keys.contains(key));
        (tab || space) && keys.contains(&Key::Meta)
            || space && keys.contains(&Key::Alt)
            || arrow && keys.contains(&Key::Control)
    } else {
        tab && keys.contains(&Key::Alt) || keys.contains(&Key::Meta) || keys == [Key::Alt]
    }
}

/// Everything up to the last of these before something ends it.
fn run(
    input: &[UserEvent],
    counts: impl Fn(&UserEvent) -> bool,
    ends: impl Fn(&UserEvent) -> bool,
) -> Option<usize> {
    let first = input.iter().position(&counts)?;
    let end = input
        .iter()
        .skip(first)
        .position(ends)
        .map_or(input.len(), |next| first + next);
    let last = input.iter().take(end).rposition(counts)?;
    Some(last + 1)
}

/// Something has to be taken hold of where the step begins, or be let go where
/// it ends. People also drag windows around, and mark words.
fn dragged(input: &[UserEvent], from: Rect, to: Option<Rect>) -> Option<usize> {
    let mut start: Option<Point> = None;
    for (index, event) in input.iter().enumerate() {
        match (event.input, start) {
            (UserInput::ButtonDown { at, .. }, _) => start = Some(at),
            (UserInput::ButtonUp { at, .. }, Some(begun)) => {
                let is_it = from.contains(begun) || to.is_some_and(|to| to.contains(at));
                if is_it && (at.x - begun.x).hypot(at.y - begun.y) > REACH {
                    return Some(index + 1);
                }
                start = None;
            }
            _ => {}
        }
    }
    None
}

/// Whether the second window belongs to the app of the first. Many of Windows'
/// own modern apps are shown by one program, and have nothing to do with each
/// other. The Start menu is shown by one, and what is found in it by another.
/// Whoever clicks the desktop or the taskbar has not come back to a folder.
pub(crate) fn are_of_one_app(one: &OpenWindow, other: &OpenWindow) -> bool {
    const HOST: &str = "ApplicationFrameHost";
    let is_start = |window: &OpenWindow| is_any(&window.app, START_MENUS);
    one.id == other.id
        || one.app == other.app
            && !one.app.eq_ignore_ascii_case(HOST)
            && (is_desktop(one) || !is_desktop(other))
        || is_start(one) && is_start(other)
}

/// The desktop and the taskbar belong to the file manager. It is always there,
/// and nothing of it is open.
fn is_desktop(window: &OpenWindow) -> bool {
    ["explorer", "Finder"].contains(&window.app.as_str())
        && ["", "Program Manager"].contains(&window.title.as_str())
}

/// Whether a click there is for going to another app: the desktop, the taskbar
/// or the Dock.
pub(crate) fn has_other_apps(window: &OpenWindow) -> bool {
    is_desktop(window) || window.app == "Dock"
}

/// Whether the first text has all the words of the second, one after the other.
/// "Password reset" does not have the word "Word".
pub(crate) fn has_words(text: &str, words: &str) -> bool {
    let plain = |text: &str| -> String {
        text.to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .fold(" ".to_owned(), |plain, word| plain + word + " ")
    };
    let words = plain(words);
    !words.trim().is_empty() && plain(text).contains(&words)
}

fn is_called(window: &OpenWindow, title: &str) -> bool {
    has_words(&window.title, title) || has_words(&window.app, title)
}

/// Whether a window belongs to the app that is meant. Windows knows some of
/// them by other names than people do, but they put their own at the end of
/// the title: "WINWORD" shows "Letter - Word".
pub(crate) fn is_app(window: &OpenWindow, name: &str) -> bool {
    if is_desktop(window) {
        return false;
    }
    let title = window.title.replace(['–', '—'], "-");
    let end = title.rsplit(" - ").next().unwrap_or_default();
    [window.app.as_str(), end]
        .into_iter()
        .any(|known| has_words(known, name) || has_words(name, known))
}

#[cfg(test)]
mod tests {
    use std::iter;

    use sky_platform::WindowId;

    use super::*;

    const LEFT: Option<MouseButton> = Some(MouseButton::Left);
    const RIGHT: Option<MouseButton> = Some(MouseButton::Right);
    const KEY: UserInput = UserInput::KeyDown {
        escape: false,
        switches: false,
    };
    const KEY_UP: UserInput = UserInput::KeyUp { escape: false };
    const ESCAPE: UserInput = UserInput::KeyDown {
        escape: true,
        switches: false,
    };
    /// Alt, or Tab while it is held.
    const SWITCH: UserInput = UserInput::KeyDown {
        escape: false,
        switches: true,
    };
    const WHEEL: UserInput = UserInput::Wheel;
    /// Inside the button, beside it, and far away.
    const IN: (f64, f64) = (120.0, 110.0);
    const BESIDE: (f64, f64) = (300.0, 110.0);

    fn button(id: u32) -> Element {
        Element {
            id,
            role: "button",
            label: "Save".into(),
            value: None,
            bounds: Rect::new(100.0, 100.0, 80.0, 20.0),
            enabled: true,
            focused: false,
            on: None,
            secure: false,
        }
    }

    fn click(button: MouseButton, count: u8) -> Move {
        Move::Click {
            at: Point::new(140.0, 110.0),
            element: None,
            button,
            count,
        }
    }

    fn down(button: Option<MouseButton>, (x, y): (f64, f64)) -> UserInput {
        UserInput::ButtonDown {
            button,
            at: Point::new(x, y),
        }
    }

    fn up(button: Option<MouseButton>, (x, y): (f64, f64)) -> UserInput {
        UserInput::ButtonUp {
            button,
            at: Point::new(x, y),
        }
    }

    fn window(id: u64, app: &str, title: &str) -> OpenWindow {
        OpenWindow {
            id: WindowId(id),
            app: app.into(),
            title: title.into(),
        }
    }

    /// Something that happens while a step is shown, by milliseconds.
    enum Then {
        Input(UserInput),
        /// The same, in one of our own windows.
        Ours(UserInput),
        /// The control is like this from now on, or gone.
        Control(Option<Element>),
        Front(OpenWindow),
    }
    use Then::{Control, Front, Input, Ours};

    /// Plays what happens in steps of 50 ms, and returns the first verdict and
    /// when it came.
    fn follow(step: &Move, times: u32, events: Vec<(u64, Then)>) -> Option<(u64, Followed)> {
        follow_from(step, Some(button(1)), times, events)
    }

    fn follow_from(
        step: &Move,
        control: Option<Element>,
        times: u32,
        events: Vec<(u64, Then)>,
    ) -> Option<(u64, Followed)> {
        let start = Instant::now();
        let at = Some(Point::new(140.0, 110.0));
        let word = window(1, "Word", "Letter");
        let spots = Surroundings {
            from: None,
            windows: vec![word.clone()],
            open: vec![word.id, WindowId(2)],
        };
        let mut follow = Follow::new(step, at, control.as_ref(), spots, times, start);
        let mut glance = Glance {
            controls: control.into_iter().collect(),
            front: Some(word),
            ..Glance::default()
        };
        let mut events = events.into_iter().peekable();
        let mut input = Vec::new();
        for ms in (0..60_000).step_by(50) {
            let now = start + Duration::from_millis(ms);
            while let Some((_, then)) = events.next_if(|(when, _)| *when <= ms) {
                let mut happens = |what, in_our_window| {
                    input.push(UserEvent {
                        input: what,
                        in_our_window,
                        at: now,
                    });
                };
                match then {
                    Input(what) => happens(what, false),
                    Ours(what) => happens(what, true),
                    Control(control) => glance.controls = control.into_iter().collect(),
                    Front(front) => glance.front = Some(front),
                }
            }
            if let Some(verdict) = follow.look(&input, now) {
                return Some((ms, verdict));
            }
            follow.keep_up(&glance, now);
        }
        None
    }

    #[test]
    fn clicks_are_noticed_by_where_they_are() {
        use Followed::{Did, Else};
        let single = click(MouseButton::Left, 1);
        let double = click(MouseButton::Left, 2);
        let right = click(MouseButton::Right, 1);
        for (name, step, events, verdict) in [
            (
                "a click on it",
                &single,
                vec![(100, Input(down(LEFT, IN))), (200, Input(up(LEFT, IN)))],
                Some((900, Did(2))),
            ),
            (
                "a click beside it, while it is still there",
                &single,
                vec![
                    (100, Input(down(LEFT, BESIDE))),
                    (200, Input(up(LEFT, BESIDE))),
                ],
                Some((8100, Else)),
            ),
            (
                "a click in our own window",
                &single,
                vec![
                    (100, Ours(down(LEFT, BESIDE))),
                    (200, Ours(up(LEFT, BESIDE))),
                ],
                None,
            ),
            (
                "the other button",
                &single,
                vec![(100, Input(down(RIGHT, IN))), (200, Input(up(RIGHT, IN)))],
                Some((8100, Else)),
            ),
            (
                "the right button when it is wanted",
                &right,
                vec![(100, Input(down(RIGHT, IN))), (200, Input(up(RIGHT, IN)))],
                Some((900, Did(2))),
            ),
            (
                "two clicks, however slow",
                &double,
                vec![
                    (100, Input(down(LEFT, IN))),
                    (150, Input(up(LEFT, IN))),
                    (900, Input(down(LEFT, IN))),
                    (950, Input(up(LEFT, IN))),
                ],
                Some((1650, Did(4))),
            ),
            (
                "one click where two are wanted",
                &double,
                vec![(100, Input(down(LEFT, IN))), (150, Input(up(LEFT, IN)))],
                Some((8100, Else)),
            ),
            (
                "pressed on it and let go beside it",
                &single,
                vec![(100, Input(down(LEFT, IN))), (200, Input(up(LEFT, BESIDE)))],
                Some((8100, Else)),
            ),
            (
                "held for a while",
                &single,
                vec![(100, Input(down(LEFT, IN))), (4000, Input(up(LEFT, IN)))],
                Some((4700, Did(2))),
            ),
        ] {
            assert_eq!(follow(step, 1, events), verdict, "{name}");
        }
        // Nothing at all, for a minute.
        assert_eq!(follow(&single, 1, Vec::new()), None);
    }

    #[test]
    fn a_spot_is_somewhere_else_once_the_page_has_moved() {
        use Followed::{Did, Else};
        let step = click(MouseButton::Left, 1);
        let click_at = |ms| [(ms, Input(down(LEFT, IN))), (ms + 100, Input(up(LEFT, IN)))];
        let scrolls_first = || {
            iter::once((100, Input(WHEEL)))
                .chain(click_at(500))
                .collect()
        };
        assert_eq!(
            follow_from(&step, None, 1, scrolls_first()),
            Some((3100, Else))
        );
        // A control moves along, and tells where it is.
        assert_eq!(follow(&step, 1, scrolls_first()), Some((1300, Did(3))));
        // The card has scrolled, and not the page.
        let ours = iter::once((100, Ours(WHEEL)))
            .chain(click_at(500))
            .collect();
        assert_eq!(follow_from(&step, None, 1, ours), Some((1300, Did(3))));
    }

    #[test]
    fn a_list_that_is_partly_out_of_sight_has_not_been_scrolled() {
        let step = Move::Scroll {
            at: None,
            element: None,
            right: 0,
            down: 3,
        };
        let cut = |y, height| {
            Some(Element {
                bounds: Rect::new(100.0, y, 80.0, height),
                ..button(1)
            })
        };
        // The first look at it alone shows less of it.
        assert_eq!(follow(&step, 1, vec![(0, Control(cut(110.0, 10.0)))]), None);
        // This is what scrolling looks like without an event.
        let moved = vec![
            (0, Control(cut(110.0, 10.0))),
            (500, Control(cut(60.0, 20.0))),
        ];
        assert_eq!(follow(&step, 1, moved), Some((3000, Followed::Did(0))));
    }

    #[test]
    fn a_click_on_our_own_card_reaches_no_control() {
        let start = Instant::now();
        let spots = Surroundings::default();
        let single = click(MouseButton::Left, 1);
        let mut follow = Follow::new(&single, None, Some(&button(1)), spots, 1, start);
        let input = [down(LEFT, IN), up(LEFT, IN)].map(|input| UserEvent {
            input,
            in_our_window: true,
            at: start,
        });
        let later = start + SETTLED;
        // Windows knows which window was hit.
        follow.knows_where_clicks_go = true;
        assert_eq!(follow.look(&input, later), None);
        // A Mac says this of every click after the card had the keyboard.
        follow.knows_where_clicks_go = false;
        assert_eq!(follow.look(&input, later), Some(Followed::Did(2)));
    }

    #[test]
    fn a_control_may_move_or_go_away_with_the_click() {
        use Followed::{Did, Else};
        let step = click(MouseButton::Left, 1);
        let moved = |x| {
            Some(Element {
                bounds: Rect::new(x, 100.0, 80.0, 20.0),
                ..button(1)
            })
        };
        let there = |at| vec![(500, Input(down(LEFT, at))), (550, Input(up(LEFT, at)))];
        let with = |first: Vec<(u64, Then)>, then: Vec<(u64, Then)>| {
            first.into_iter().chain(then).collect::<Vec<_>>()
        };
        for (name, events, verdict) in [
            (
                "a menu that closes with the click",
                with(there(IN), vec![(600, Control(None))]),
                Some((1250, Did(2))),
            ),
            (
                "scrolled, and clicked where it is now",
                with(
                    vec![(100, Input(WHEEL)), (150, Control(moved(280.0)))],
                    there(BESIDE),
                ),
                Some((1250, Did(2 + 1))),
            ),
            (
                "scrolled, and clicked where it was",
                with(
                    vec![(100, Input(WHEEL)), (150, Control(moved(280.0)))],
                    there(IN),
                ),
                Some((8500, Else)),
            ),
            (
                "a menu that closes by itself",
                vec![(1000, Control(None))],
                Some((3500, Else)),
            ),
            (
                "a page that builds it anew",
                vec![(1000, Control(None)), (1400, Control(Some(button(1))))],
                None,
            ),
            (
                "scrolling alone, while it can be followed",
                vec![(100, Input(WHEEL)), (400, Input(WHEEL))],
                None,
            ),
        ] {
            assert_eq!(follow(&step, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn what_goes_on_elsewhere_is_no_step() {
        use Followed::Else;
        let step = click(MouseButton::Left, 1);
        let stray = |at| Input(down(LEFT, at));
        let word = || window(1, "Word", "Letter");
        let chat = || window(2, "Chat", "Ana");
        let dialog = || window(3, "Word", "Save as");
        for (name, events, verdict) in [
            (
                "they answer a message for a while",
                vec![
                    (100, Front(chat())),
                    (200, stray(BESIDE)),
                    (300, Input(up(LEFT, BESIDE))),
                    (400, Input(KEY)),
                ],
                None,
            ),
            (
                "and come back, which begins anew",
                vec![
                    (100, Front(chat())),
                    (200, Input(KEY)),
                    (20_000, Front(word())),
                ],
                None,
            ),
            (
                "and come back with a click beside it",
                vec![
                    (100, Front(chat())),
                    (200, Input(KEY)),
                    (20_000, stray(BESIDE)),
                    (20_100, Input(up(LEFT, BESIDE))),
                    (20_200, Front(word())),
                ],
                Some((28_000, Else)),
            ),
            (
                "a dialog of the same app opens",
                vec![
                    (100, stray(BESIDE)),
                    (150, Input(up(LEFT, BESIDE))),
                    (200, Front(dialog())),
                ],
                Some((2650, Else)),
            ),
        ] {
            assert_eq!(follow(&step, 1, events), verdict, "{name}");
        }
    }

    /// Alt and Tab, and then the other app.
    fn to_the_chat(at: u64) -> Vec<(u64, Then)> {
        vec![
            (at, Input(SWITCH)),
            (at + 50, Input(SWITCH)),
            (at + 100, Input(KEY_UP)),
            (at + 150, Input(KEY_UP)),
            (at + 200, Front(window(2, "Chat", "Ana"))),
        ]
    }

    /// The same way back.
    fn back_again(at: u64) -> Vec<(u64, Then)> {
        let mut events = to_the_chat(at);
        events.pop();
        events.push((at + 200, Front(window(1, "Word", "Letter"))));
        events
    }

    fn one_after_the_other(parts: Vec<Vec<(u64, Then)>>) -> Vec<(u64, Then)> {
        parts.into_iter().flatten().collect()
    }

    fn keys(keys: &[Key]) -> Move {
        Move::PressKeys(keys.to_vec())
    }

    #[test]
    fn nothing_in_another_app_completes_a_step() {
        let point = Point::new(140.0, 110.0);
        let far = (500.0, 480.0);
        // They write, turn the wheel and move something there.
        let busy = |at: u64| {
            vec![
                (at, Input(KEY)),
                (at + 50, Input(KEY_UP)),
                (at + 1000, Input(WHEEL)),
                (at + 2000, Input(down(LEFT, BESIDE))),
                (at + 2500, Input(up(LEFT, far))),
            ]
        };
        let hidden = || {
            Control(Some(Element {
                bounds: Rect::new(100.0, 100.0, 0.0, 0.0),
                ..button(1)
            }))
        };
        let button_with_keyboard = Element {
            focused: true,
            ..button(1)
        };
        for (name, step, control) in [
            ("typing", Move::TypeText("Ana".into()), button(1)),
            (
                "a shortcut",
                keys(&[Key::Control, Key::Char('s')]),
                button(1),
            ),
            (
                "scrolling",
                Move::Scroll {
                    at: Some(point),
                    element: None,
                    right: 0,
                    down: 5,
                },
                button(1),
            ),
            (
                "dragging",
                Move::Drag {
                    from: point,
                    to: point,
                },
                button(1),
            ),
            (
                "a button that has the keyboard",
                click(MouseButton::Left, 1),
                button_with_keyboard,
            ),
            (
                "opening something",
                Move::OpenApp("Notepad".into()),
                button(1),
            ),
            (
                "another window",
                Move::FocusWindow("Report".into()),
                button(1),
            ),
        ] {
            // Only a look at a message.
            let events = to_the_chat(100);
            let verdict = follow_from(&step, Some(control.clone()), 1, events);
            assert_eq!(verdict, None, "{name}: gone to the chat");
            // The chat lies over the control, and they answer there.
            let events = one_after_the_other(vec![
                to_the_chat(100),
                vec![(350, hidden())],
                busy(1000),
                vec![(9000, Control(Some(control.clone())))],
                back_again(9100),
            ]);
            let verdict = follow_from(&step, Some(control), 1, events);
            assert_eq!(verdict, None, "{name}: answered there, and came back");
        }
    }

    #[test]
    fn two_apps_in_one_program_are_two_apps() {
        let hosted = |id, title| window(id, "ApplicationFrameHost", title);
        let (settings, tasks) = (hosted(1, "Settings"), hosted(5, "To Do"));
        assert!(are_of_one_app(&settings, &hosted(1, "Settings > Sound")));
        assert!(!are_of_one_app(&settings, &tasks));
        assert!(are_of_one_app(
            &window(1, "Word", "A"),
            &window(2, "Word", "B")
        ));
        assert!(!are_of_one_app(
            &window(1, "Word", "A"),
            &window(2, "Chat", "A")
        ));
        // Two programs for one Start menu.
        assert!(are_of_one_app(
            &window(1, "StartMenuExperienceHost", "Start"),
            &window(2, "SearchHost", "Search")
        ));
    }

    #[test]
    fn a_spot_is_only_clicked_in_its_own_app() {
        use Followed::Did;
        let step = click(MouseButton::Left, 1);
        let at = |ms| vec![(ms, Input(down(LEFT, IN))), (ms + 50, Input(up(LEFT, IN)))];
        // The chat lies over the spot, and nothing tells.
        let chat = one_after_the_other(vec![to_the_chat(100), at(1000)]);
        assert_eq!(follow_from(&step, None, 1, chat), None);
        let and_back = one_after_the_other(vec![to_the_chat(100), at(1000), back_again(9000)]);
        assert_eq!(follow_from(&step, None, 1, and_back), None);
        // The click that brings the app back is one in it.
        let mut returns = one_after_the_other(vec![to_the_chat(100), at(9000)]);
        returns.push((9200, Front(window(1, "Word", "Letter"))));
        let verdict = follow_from(&step, None, 1, returns);
        assert_eq!(verdict, Some((9750, Did(6))));
        // Clicked, and then away at once: that counts once they are back.
        let done = one_after_the_other(vec![at(100), to_the_chat(400), back_again(9000)]);
        assert_eq!(follow_from(&step, None, 1, done), Some((9850, Did(10))));
    }

    #[test]
    fn a_step_can_be_done_after_coming_back() {
        use Followed::Did;
        let single = click(MouseButton::Left, 1);
        let text = Move::TypeText("Ana".into());
        let there = || {
            one_after_the_other(vec![
                to_the_chat(100),
                vec![(5000, Input(KEY)), (5050, Input(KEY_UP))],
            ])
        };
        let field = |value: &str| Element {
            role: "text field",
            value: Some(value.into()),
            ..button(1)
        };
        for (name, step, control, events, verdict) in [
            (
                "typed after coming back",
                &text,
                field(""),
                one_after_the_other(vec![
                    there(),
                    back_again(9000),
                    vec![(9950, Input(KEY)), (10_000, Input(KEY))],
                    vec![(10_050, Input(KEY_UP))],
                ]),
                // Nothing of what came before it is left for the next step.
                Some((12_550, Did(12))),
            ),
            (
                "typed before, and looked at once more",
                &text,
                field(""),
                one_after_the_other(vec![
                    vec![
                        (100, Input(KEY)),
                        (150, Input(KEY)),
                        (200, Input(KEY_UP)),
                        (
                            250,
                            Control(Some(Element {
                                focused: true,
                                ..field("An")
                            })),
                        ),
                    ],
                    to_the_chat(1000),
                    back_again(9000),
                ]),
                Some((11_700, Did(11))),
            ),
            (
                "the click that brings the app back",
                &single,
                button(1),
                one_after_the_other(vec![
                    there(),
                    vec![
                        (9000, Input(down(LEFT, IN))),
                        (9100, Input(up(LEFT, IN))),
                        (9200, Front(window(1, "Word", "Letter"))),
                    ],
                ]),
                Some((9800, Did(8))),
            ),
            (
                "clicked, and gone to a message at once",
                &single,
                button(1),
                one_after_the_other(vec![
                    vec![(100, Input(down(LEFT, IN))), (150, Input(up(LEFT, IN)))],
                    to_the_chat(400),
                    back_again(9000),
                ]),
                Some((9850, Did(10))),
            ),
        ] {
            assert_eq!(
                follow_from(step, Some(control), 1, events),
                verdict,
                "{name}"
            );
        }
    }

    #[test]
    fn a_step_may_be_in_another_window_than_the_one_in_front() {
        // Two windows stand side by side, and the step is in the other one.
        let step = click(MouseButton::Left, 1);
        let (word, chrome) = (window(1, "Word", "Letter"), window(7, "Chrome", "News"));
        let spots = Surroundings {
            windows: vec![word.clone(), chrome.clone()],
            ..Surroundings::default()
        };
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut follow = Follow::new(&step, None, Some(&button(1)), spots, 1, start);
        let see = |follow: &mut Follow, front: &OpenWindow, ms| {
            let glance = Glance {
                controls: vec![button(1)],
                front: Some(front.clone()),
                ..Glance::default()
            };
            follow.keep_up(&glance, at(ms));
            follow.is_away()
        };
        assert!(!see(&mut follow, &word, 50));
        assert!(!see(&mut follow, &chrome, 1000));
        assert!(see(&mut follow, &window(2, "Chat", "Ana"), 1500));
        assert!(!see(&mut follow, &chrome, 2000));
        let input = [down(LEFT, IN), up(LEFT, IN)].map(|input| UserEvent {
            input,
            in_our_window: false,
            at: at(3000),
        });
        assert_eq!(follow.look(&input, at(3700)), Some(Followed::Did(2)));
    }

    #[test]
    fn a_step_may_lead_to_another_app() {
        use Followed::{Did, Else};
        let other = |at| (at, Front(window(7, "Chrome", "News")));
        let held = if cfg!(target_os = "macos") {
            Key::Meta
        } else {
            Key::Alt
        };
        for (name, step, events, verdict) in [
            (
                "a click on the taskbar",
                click(MouseButton::Left, 1),
                vec![
                    (100, Input(down(LEFT, IN))),
                    (150, Input(up(LEFT, IN))),
                    other(300),
                ],
                Some((850, Did(2))),
            ),
            (
                "the keys that are for that",
                keys(&[held, Key::Tab]),
                vec![
                    (100, Input(SWITCH)),
                    (150, Input(SWITCH)),
                    (200, Input(KEY_UP)),
                    (250, Input(KEY_UP)),
                    other(400),
                ],
                Some((950, Did(2))),
            ),
            (
                "Enter in the Start menu",
                keys(&[Key::Enter]),
                vec![(100, Input(KEY)), (150, Input(KEY_UP)), other(300)],
                Some((850, Did(1))),
            ),
            (
                "a name typed there, with Enter",
                Move::TypeText("chrome".into()),
                vec![
                    (100, Input(KEY)),
                    (150, Input(KEY_UP)),
                    (300, Input(KEY)),
                    (350, Input(KEY_UP)),
                    other(500),
                ],
                Some((2850, Did(3))),
            ),
            // Windows calls it by a name that the model does not know.
            (
                "an app that was not open before",
                Move::OpenApp("Browser".into()),
                vec![
                    (100, Input(down(LEFT, BESIDE))),
                    (150, Input(up(LEFT, BESIDE))),
                    other(300),
                ],
                Some((8100, Else)),
            ),
        ] {
            assert_eq!(follow(&step, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn a_link_may_be_clicked_twice() {
        use Followed::Did;
        let step = click(MouseButton::Left, 1);
        let events = vec![
            (100, Input(down(LEFT, IN))),
            (150, Input(up(LEFT, IN))),
            (250, Input(down(LEFT, IN))),
            (300, Input(up(LEFT, IN))),
            (400, Front(window(7, "Chrome", "News"))),
        ];
        assert_eq!(follow(&step, 1, events), Some((1000, Did(2))));
    }

    #[test]
    fn going_away_by_writing_a_name_is_no_step() {
        // On a Mac: Command and Space, "mess" and Enter. No window tells of
        // Spotlight, so it looks as if they were writing in this app.
        let spotlight = || {
            let mut events = vec![(100, Input(SWITCH)), (150, Input(KEY_UP))];
            for at in [300, 400, 500, 600, 900] {
                events.extend([(at, Input(KEY)), (at + 50, Input(KEY_UP))]);
            }
            events.push((1200, Front(window(7, "Messages", "Ana"))));
            events
        };
        let scroll = Move::Scroll {
            at: None,
            element: None,
            right: 0,
            down: 5,
        };
        for step in [
            Move::TypeText("Ana Ruiz".into()),
            keys(&[Key::Control, Key::Char('s')]),
            scroll,
        ] {
            assert_eq!(follow(&step, 1, spotlight()), None, "{step:?}");
        }
        // Closing an app leads to the one behind it, and Alt is a part of that.
        let close = keys(&[Key::Alt, Key::F(4)]);
        let events = vec![
            (100, Input(SWITCH)),
            (200, Input(KEY)),
            (250, Input(KEY_UP)),
            (300, Input(KEY_UP)),
            (400, Front(window(7, "Messages", "Ana"))),
        ];
        let verdict = follow(&close, 1, events);
        assert_eq!(verdict, Some((1000, Followed::Did(2))));
    }

    #[test]
    fn a_single_key_is_no_text() {
        use Followed::{Did, Else};
        let tab = || {
            vec![
                (100, Input(KEY)),
                (150, Input(KEY_UP)),
                (
                    200,
                    Control(Some(Element {
                        focused: true,
                        ..button(1)
                    })),
                ),
            ]
        };
        // Tab leads to the field, and then they think.
        for text in ["Ana", ""] {
            let text = Move::TypeText(text.into());
            assert_eq!(follow(&text, 1, tab()), Some((8100, Else)));
        }
        let number = Move::TypeText("5".into());
        assert_eq!(follow(&number, 1, tab()), Some((2650, Did(1))));
    }

    #[test]
    fn only_what_fits_a_step_may_have_been_it() {
        let events = |inputs: &[UserInput]| -> Vec<UserEvent> {
            let event = |input: &UserInput| UserEvent {
                input: *input,
                in_our_window: false,
                at: Instant::now(),
            };
            inputs.iter().map(event).collect()
        };
        let single = click(MouseButton::Left, 1);
        let text = Move::TypeText("Hi".into());
        for (step, inputs, may) in [
            (&single, vec![down(LEFT, IN)], true),
            (&single, vec![down(LEFT, BESIDE), WHEEL], false),
            (&single, vec![KEY], true),
            (&single, vec![SWITCH, KEY_UP], false),
            (&text, vec![down(LEFT, BESIDE)], true),
            (&text, vec![], false),
        ] {
            let found = may_have_done(step, &button(1), &events(&inputs));
            assert_eq!(found, may, "{step:?} {inputs:?}");
        }
    }

    #[test]
    fn what_was_done_early_is_used_up() {
        let events = |inputs: &[UserInput]| -> Vec<UserEvent> {
            let at = Instant::now();
            let event = |input: &UserInput| UserEvent {
                input: *input,
                in_our_window: false,
                at,
            };
            inputs.iter().map(event).collect()
        };
        let text = Move::TypeText("Hi".into());
        let single = click(MouseButton::Left, 1);
        let field = button(1);
        // A click into the next field, the words, and the click after them.
        let input = events(&[
            down(LEFT, IN),
            up(LEFT, IN),
            KEY,
            KEY_UP,
            KEY,
            KEY_UP,
            down(LEFT, BESIDE),
            up(LEFT, BESIDE),
        ]);
        assert_eq!(used_by(&text, &field, &input), 5);
        assert_eq!(used_by(&single, &field, &input), 2);
        assert_eq!(used_by(&keys(&[Key::Enter]), &field, &input), 0);
        assert_eq!(used_by(&text, &field, &[]), 0);
    }

    #[test]
    fn people_without_a_mouse_are_noticed_too() {
        use Followed::{Did, Else};
        let step = click(MouseButton::Left, 1);
        let focused = Some(Element {
            focused: true,
            ..button(1)
        });
        let tab = || {
            vec![
                (100, Input(KEY)),
                (150, Input(KEY_UP)),
                (200, Control(focused.clone())),
            ]
        };
        // Tab alone only gets there.
        assert_eq!(follow(&step, 1, tab()), Some((8100, Else)));
        let mut enter = tab();
        enter.extend([(1000, Input(KEY)), (1050, Input(KEY_UP))]);
        assert_eq!(follow(&step, 1, enter), Some((1750, Did(3))));
    }

    #[test]
    fn typing_and_shortcuts_are_noticed_without_the_keys() {
        use Followed::{Did, Else};
        let text = Move::TypeText("Hello".into());
        let keys = keys(&[Key::Control, Key::Char('b')]);
        let typing = |count: u64, pause: u64| -> Vec<(u64, Then)> {
            (0..count)
                .map(|index| 100 + index * pause)
                .flat_map(|down| [(down, Input(KEY)), (down + 50, Input(KEY_UP))])
                .collect()
        };
        for (name, step, events, verdict) in [
            (
                "typing, with time to think",
                &text,
                typing(3, 2000),
                Some((6650, Did(5))),
            ),
            (
                "someone who looks for each key",
                &text,
                typing(8, 1000),
                Some((9650, Did(15))),
            ),
            (
                "typing, and then a click on something",
                &text,
                {
                    let mut events = typing(3, 200);
                    events.extend([
                        (900, Input(down(LEFT, BESIDE))),
                        (950, Input(up(LEFT, BESIDE))),
                    ]);
                    events
                },
                Some((1650, Did(5))),
            ),
            (
                "a word that is corrected with a click into the field",
                &text,
                {
                    let mut events = typing(3, 200);
                    events.extend([
                        (900, Input(down(LEFT, IN))),
                        (950, Input(up(LEFT, IN))),
                        (1500, Input(KEY)),
                        (1550, Input(KEY_UP)),
                    ]);
                    events
                },
                Some((4050, Did(9))),
            ),
            (
                "typing into our own card",
                &text,
                vec![(100, Ours(KEY)), (200, Ours(KEY))],
                None,
            ),
            (
                "a shortcut",
                &keys,
                vec![
                    (100, Input(KEY)),
                    (300, Input(KEY)),
                    (400, Input(KEY_UP)),
                    (450, Input(KEY_UP)),
                ],
                Some((1150, Did(2))),
            ),
            (
                "Escape is a key as well",
                &keys,
                vec![(100, Input(ESCAPE))],
                Some((800, Did(1))),
            ),
            (
                "but it types nothing",
                &text,
                vec![(100, Input(ESCAPE))],
                Some((8100, Else)),
            ),
            (
                "a click when keys are wanted",
                &keys,
                vec![(100, Input(down(LEFT, IN))), (150, Input(up(LEFT, IN)))],
                Some((8100, Else)),
            ),
        ] {
            let field = (step == &text).then(|| button(1));
            assert_eq!(follow_from(step, field, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn dragging_scrolling_and_opening_are_noticed() {
        use Followed::{Did, Else};
        let point = Point::new(140.0, 110.0);
        let drag = Move::Drag {
            from: point,
            to: Point::new(500.0, 500.0),
        };
        let scroll = Move::Scroll {
            at: Some(point),
            element: None,
            right: 0,
            down: 5,
        };
        let open = Move::OpenApp("Notepad".into());
        let far = (500.0, 480.0);
        let lower = Some(Element {
            bounds: Rect::new(100.0, 40.0, 80.0, 20.0),
            ..button(1)
        });
        for (name, step, events, verdict) in [
            (
                "a drag",
                &drag,
                vec![(100, Input(down(LEFT, IN))), (1500, Input(up(LEFT, far)))],
                Some((2200, Did(2))),
            ),
            (
                "something else that is let go where it belongs",
                &drag,
                vec![
                    (100, Input(down(LEFT, BESIDE))),
                    (1500, Input(up(LEFT, IN))),
                ],
                Some((2200, Did(2))),
            ),
            (
                "a window that is moved out of the way",
                &drag,
                vec![
                    (100, Input(down(LEFT, BESIDE))),
                    (1500, Input(up(LEFT, far))),
                ],
                Some((8100, Else)),
            ),
            (
                "a click is no drag",
                &drag,
                vec![(100, Input(down(LEFT, IN))), (200, Input(up(LEFT, IN)))],
                Some((8100, Else)),
            ),
            (
                "the wheel, with stops to look",
                &scroll,
                vec![
                    (100, Input(WHEEL)),
                    (1600, Input(WHEEL)),
                    (3600, Input(WHEEL)),
                ],
                Some((6100, Did(3))),
            ),
            (
                "a click on what they were scrolling for",
                &scroll,
                vec![
                    (100, Input(WHEEL)),
                    (600, Input(down(LEFT, BESIDE))),
                    (700, Input(up(LEFT, BESIDE))),
                ],
                Some((1400, Did(1))),
            ),
            (
                "something of the same app that lies over it",
                &scroll,
                vec![(
                    500,
                    Control(Some(Element {
                        bounds: Rect::new(100.0, 100.0, 0.0, 0.0),
                        ..button(1)
                    })),
                )],
                None,
            ),
            (
                "a touchpad that tells nobody",
                &scroll,
                vec![(500, Control(lower))],
                Some((3000, Did(0))),
            ),
            (
                "an app, however it was opened",
                &open,
                vec![
                    (100, Input(KEY)),
                    (200, Input(KEY)),
                    (900, Front(window(2, "notepad", "Untitled"))),
                ],
                Some((1600, Did(2))),
            ),
        ] {
            assert_eq!(follow(step, 1, events), verdict, "{name}");
        }
    }

    #[test]
    fn a_control_shows_what_no_event_tells() {
        use Followed::{Did, Else};
        let single = click(MouseButton::Left, 1);
        let double = click(MouseButton::Left, 2);
        let text = Move::TypeText("Hello".into());
        let field = |focused, value: &str| Element {
            role: "text field",
            focused,
            value: Some(value.into()),
            ..button(1)
        };
        let off = Element {
            on: Some(false),
            ..button(1)
        };
        let on = Element {
            on: Some(true),
            ..button(1)
        };
        for (name, step, first, events, verdict) in [
            (
                "a tap on a box that is ticked now",
                &single,
                &off,
                vec![(1000, Control(Some(on.clone())))],
                Some((1700, Did(0))),
            ),
            (
                "the first half of a double click chooses it",
                &double,
                &off,
                vec![
                    (100, Input(down(LEFT, IN))),
                    (150, Input(up(LEFT, IN))),
                    (200, Control(Some(on.clone()))),
                ],
                Some((8100, Else)),
            ),
            (
                "a field that has the keyboard now",
                &single,
                &field(false, ""),
                vec![(1000, Control(Some(field(true, ""))))],
                Some((1700, Did(0))),
            ),
            (
                "words that were dictated, with a pause",
                &text,
                &field(true, ""),
                vec![
                    (1000, Control(Some(field(true, "Hel")))),
                    (3000, Control(Some(field(true, "Hello")))),
                ],
                Some((5500, Did(0))),
            ),
        ] {
            assert_eq!(
                follow_from(step, Some(first.clone()), 1, events),
                verdict,
                "{name}"
            );
        }
    }

    #[test]
    fn what_the_user_has_done_already_need_not_be_shown() {
        let single = click(MouseButton::Left, 1);
        let double = click(MouseButton::Left, 2);
        let text = Move::TypeText("Ana".into());
        let field = |focused, value: Option<&str>| Element {
            role: "text field",
            focused,
            value: value.map(str::to_owned),
            ..button(1)
        };
        let ticked = |on| Element {
            on: Some(on),
            ..button(1)
        };
        for (name, step, planned, now, done) in [
            (
                "a full field",
                &text,
                field(false, None),
                field(false, Some("Ana")),
                true,
            ),
            (
                "an empty one",
                &text,
                field(false, None),
                field(true, None),
                false,
            ),
            // It was that way when the model saw it.
            (
                "one to change",
                &text,
                field(false, Some("Bob")),
                field(false, Some("Bob")),
                false,
            ),
            (
                "a field with the keyboard",
                &single,
                field(false, None),
                field(true, None),
                true,
            ),
            (
                "opening something in it",
                &double,
                field(false, None),
                field(true, None),
                false,
            ),
            ("a ticked box", &single, ticked(false), ticked(true), true),
            (
                "an untouched one",
                &single,
                ticked(true),
                ticked(true),
                false,
            ),
            ("a button", &single, button(1), button(1), false),
        ] {
            assert_eq!(is_done(step, Some(&planned), &now), done, "{name}");
        }
        // A control that the model has not seen, from a menu.
        assert!(!is_done(&single, None, &ticked(true)));
        assert!(!is_done(&text, None, &field(false, Some("Ana"))));
    }

    #[test]
    fn the_same_step_again_is_waited_for_longer() {
        let step = click(MouseButton::Left, 1);
        let stray = || {
            vec![
                (100, Input(down(LEFT, BESIDE))),
                (150, Input(up(LEFT, BESIDE))),
            ]
        };
        for (times, ms) in [(1, 8100), (2, 16_100), (4, 32_100), (9, 32_100)] {
            assert_eq!(
                follow(&step, times, stray()),
                Some((ms, Followed::Else)),
                "{times}"
            );
        }
    }

    #[test]
    fn what_was_looked_into_is_not_looked_into_again() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let step = click(MouseButton::Left, 1);
        let nowhere = Surroundings::default();
        let mut follow = Follow::new(&step, None, Some(&button(1)), nowhere, 1, start);
        follow.keep_up(&Glance::default(), at(100));
        assert_eq!(follow.look(&[], at(2700)), Some(Followed::Else));
        // The same picture as before: the page has only built it anew.
        follow.wait_on(at(2700));
        follow.keep_up(&Glance::default(), at(2800));
        assert_eq!(follow.look(&[], at(30_000)), None);
        // It can still be clicked where it was.
        let input = [down(LEFT, IN), up(LEFT, IN)].map(|input| UserEvent {
            input,
            in_our_window: false,
            at: at(31_000),
        });
        assert_eq!(follow.look(&input, at(31_700)), Some(Followed::Did(2)));
    }

    #[test]
    fn apps_are_found_as_people_call_them() {
        for (app, title, name, found) in [
            ("notepad", "Untitled - Notepad", "Notepad", true),
            ("WINWORD", "Letter - Word", "Word", true),
            ("WINWORD", "Letter - Word", "Microsoft Word", true),
            ("chrome", "Weather - Google Chrome", "Chrome", true),
            ("chrome", "", "Google Chrome", true),
            ("Safari", "", "safari", true),
            ("ApplicationFrameHost", "Settings", "Settings", true),
            ("explorer", "Documents", "Word", false),
            ("explorer", "Documents", "File Explorer", true),
            // Nothing of it is open but the desktop and the taskbar.
            ("explorer", "Program Manager", "File Explorer", false),
            ("explorer", "", "Explorer", false),
            ("Finder", "", "Finder", false),
            ("Finder", "Downloads", "Finder", true),
            // A page about it, and a word that only contains it.
            (
                "chrome",
                "Word for beginners - Google Chrome",
                "Word",
                false,
            ),
            ("chrome", "Password reset - Google Chrome", "Word", false),
            ("Mail", "", "", false),
            ("Mail", "Inbox", "", false),
        ] {
            assert_eq!(
                is_app(&window(1, app, title), name),
                found,
                "{title} {name}"
            );
        }
        for (app, title, wanted, found) in [
            (
                "chrome",
                "Weather in Delhi - Google Chrome",
                "weather in delhi",
                true,
            ),
            ("Mail", "Inbox", "Mail", true),
            ("chrome", "Password reset", "Word", false),
        ] {
            assert_eq!(is_called(&window(1, app, title), wanted), found, "{wanted}");
        }
    }
}
