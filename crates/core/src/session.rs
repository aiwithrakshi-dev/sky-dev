//! Controls a running task from outside.

use std::{
    collections::VecDeque,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use sky_platform::{KNOWS_WHERE_CLICKS_GO, Point, Rect, UserEvent, UserInput};
use sky_providers::CancellationToken;
use tokio::{
    sync::{Notify, watch},
    time::{sleep, timeout},
};

use crate::{Asks, Caution};

/// Of what the user does. Only the end of it says whether a step is over, so
/// the oldest is forgotten first.
const MOST_INPUT: usize = 256;
/// Whoever presses "I did it" in the moment in which a step appears means the
/// one before it.
const TIME_TO_SEE_IT: Duration = Duration::from_millis(400);
/// Events come this much later than the system knows of them, at most.
const TIME_TO_TELL: Duration = Duration::from_millis(250);

/// The same clock that events carry, as the task's timers see it: tests can
/// make ten minutes pass at once.
pub(crate) fn now() -> Instant {
    tokio::time::Instant::now().into_std()
}

/// Shared between the task and whoever controls it.
#[derive(Debug)]
pub struct Session {
    cancel: CancellationToken,
    paused: watch::Sender<bool>,
    /// The task waits for an answer that has no time limit, so its own time stands still.
    clock_held: watch::Sender<bool>,
    /// How often it was paused.
    pauses: AtomicU64,
    instructions: Mutex<VecDeque<String>>,
    arrived: Notify,
    /// How often they want to be asked, if they have changed that since the task
    /// began.
    caution: Mutex<Option<Caution>>,
    asks: Mutex<Option<Asks>>,
    /// Where the pointer was when they last said something, for "this" and
    /// "here".
    pointer: Mutex<Option<Point>>,
    guided: Mutex<Guided>,
}

/// What the user does while they are guided.
#[derive(Debug)]
struct Guided {
    /// Since the last look at the screen.
    input: Vec<UserEvent>,
    /// When they last did anything at all, also moving the mouse.
    last_sign: Instant,
    /// The same, but only what Sky-Dev was told of. If the system knows of
    /// something later, nobody can say what it was.
    accounted: Instant,
    /// When they said or pressed that a step is done.
    did_it: Option<Instant>,
    /// They hold the talk shortcut, so the keys are no step.
    talking: bool,
    /// They typed into the card since the last look.
    typed_to_us: bool,
    /// They are in another app than the one that the step is in.
    elsewhere: bool,
    /// They clicked or pressed something in an app since the last step was over,
    /// or did something that no event told of.
    begun: bool,
    /// Where that step was. Whoever clicks there once more has no patience, and
    /// has begun nothing else.
    again: Option<Rect>,
    /// When they last did something that no event told of, since the last step
    /// was over: with a finger on the screen, for example.
    unseen: Option<Instant>,
    /// There was no window in front when that was last looked at: the system
    /// itself asks for something, such as a permission.
    hidden: bool,
}

impl Default for Guided {
    fn default() -> Self {
        Self {
            input: Vec::new(),
            last_sign: now(),
            accounted: now(),
            did_it: None,
            talking: false,
            typed_to_us: false,
            elsewhere: false,
            begun: false,
            again: None,
            unseen: None,
            hidden: false,
        }
    }
}

impl Guided {
    fn heard_of(&mut self, at: Instant) {
        self.accounted = at;
        self.last_sign = self.last_sign.max(at);
    }
}

impl Default for Session {
    fn default() -> Self {
        Self {
            cancel: CancellationToken::new(),
            paused: watch::Sender::new(false),
            clock_held: watch::Sender::new(false),
            pauses: AtomicU64::new(0),
            instructions: Mutex::default(),
            arrived: Notify::new(),
            caution: Mutex::default(),
            asks: Mutex::default(),
            pointer: Mutex::default(),
            guided: Mutex::default(),
        }
    }
}

/// As long as this is kept, nothing runs out of time.
pub(crate) struct HeldClock<'a>(&'a watch::Sender<bool>);

impl Drop for HeldClock<'_> {
    fn drop(&mut self) {
        self.0.send_replace(false);
    }
}

/// Returns as soon as it is as wanted.
async fn until(state: &watch::Sender<bool>, wanted: bool) {
    // Fails only if the sender is gone, which the caller has.
    let _ = state.subscribe().wait_for(|is| *is == wanted).await;
}

impl Session {
    /// Ends the task at once, whatever it is doing. Cannot be undone.
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    /// Lets the current step finish thinking, but does nothing until
    /// [`resume`](Self::resume). Nothing runs out of time until then.
    pub fn pause(&self) {
        self.pauses.fetch_add(1, Ordering::Relaxed);
        self.paused.send_replace(true);
    }

    pub fn resume(&self) {
        {
            let mut guided = self.guided();
            guided.heard_of(now());
            // Pressing a button is not typing.
            guided.typed_to_us = false;
        }
        self.paused.send_replace(false);
    }

    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Changes when the user takes over. What was planned before may be wrong
    /// after that.
    pub(crate) fn pauses(&self) -> u64 {
        self.pauses.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        *self.paused.borrow()
    }

    /// Changes the task while it runs. Takes priority over the current plan,
    /// and continues a paused task.
    pub fn instruct(&self, text: String) {
        self.guided().heard_of(now());
        self.queue().push_back(text);
        self.arrived.notify_one();
        self.resume();
    }

    /// From the next step on, the user is asked this often.
    pub fn set_caution(&self, caution: Caution) {
        *self.caution.lock().unwrap_or_else(PoisonError::into_inner) = Some(caution);
    }

    /// The same for what it asks about.
    pub fn set_asks(&self, asks: Asks) {
        *self.asks.lock().unwrap_or_else(PoisonError::into_inner) = Some(asks);
    }

    pub(crate) fn asks(&self) -> Option<Asks> {
        *self.asks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn caution(&self) -> Option<Caution> {
        *self.caution.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The pointer was here when the user said what comes next. By the time
    /// that it is understood, they may have moved it.
    pub fn pointed_at(&self, at: Option<Point>) {
        *self.pointer.lock().unwrap_or_else(PoisonError::into_inner) = at;
    }

    pub(crate) fn take_pointer(&self) -> Option<Point> {
        self.pointer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// The user did something, while they are guided. Returns at once: the
    /// system waits for it.
    pub fn notice(&self, event: UserEvent) {
        let mut guided = self.guided();
        guided.heard_of(event.at);
        if self.is_paused() {
            return;
        }
        match event.input {
            UserInput::PointerMoved(_) => return,
            UserInput::KeyDown { .. } | UserInput::ButtonDown { .. } => {
                let is_key = matches!(event.input, UserInput::KeyDown { .. });
                if is_key && guided.talking {
                    return;
                }
                // Whoever goes on in their app has nothing more to say to us.
                guided.typed_to_us = event.in_our_window && (is_key || guided.typed_to_us);
                guided.begun |= begins_something_else(&event, guided.again);
            }
            UserInput::KeyUp { .. } if guided.talking => return,
            // Two fingers on a touchpad turn it a hundred times.
            UserInput::Wheel => {
                if let Some(last) = guided.input.last_mut()
                    && last.input == UserInput::Wheel
                    && last.in_our_window == event.in_our_window
                {
                    last.at = event.at;
                    return;
                }
            }
            _ => {}
        }
        if guided.input.len() == MOST_INPUT {
            guided.input.remove(0);
        }
        guided.input.push(event);
    }

    /// The user says that the step is done. `at` is when they pressed the
    /// button, or began to say it.
    pub fn did_it(&self, at: Instant) {
        let mut guided = self.guided();
        guided.did_it = Some(at);
        guided.heard_of(now());
        // They may have pressed the button with the keyboard.
        guided.typed_to_us = false;
    }

    /// The talk shortcut went down or came up.
    pub fn talks(&self, talking: bool) {
        let mut guided = self.guided();
        guided.talking = talking;
        // Its own keys came just before it.
        if talking {
            guided.input.retain(|event| {
                !matches!(
                    event.input,
                    UserInput::KeyDown { .. } | UserInput::KeyUp { .. }
                )
            });
        }
    }

    /// Whether they are writing something to Sky-Dev, and need the keyboard
    /// for it.
    #[must_use]
    pub fn is_typing_to_us(&self) -> bool {
        self.guided().typed_to_us
    }

    /// Whether a guide waits for them to come back from another app. What is
    /// said in the room meanwhile is most likely not about the step.
    #[must_use]
    pub fn is_elsewhere(&self) -> bool {
        self.guided().elsewhere
    }

    pub(crate) fn set_elsewhere(&self, elsewhere: bool) {
        let mut guided = self.guided();
        if guided.elsewhere != elsewhere {
            guided.elsewhere = elsewhere;
            tracing::info!(elsewhere, "the user went to another app, or came back");
        }
    }

    /// A control shows that they did something that no event told of.
    pub(crate) fn saw_them(&self) {
        self.guided().last_sign = now();
    }

    /// Returns once they have written nothing for so long, or have clicked
    /// somewhere, or have something to say.
    pub(crate) async fn until_they_have_typed(&self, quiet: Duration) {
        loop {
            let last = self.with_input(|input| {
                let mut input = input.iter().rev().filter(|event| !event.in_our_window);
                let last = input.find(|event| {
                    matches!(
                        event.input,
                        UserInput::KeyDown { .. } | UserInput::ButtonDown { .. }
                    )
                });
                (last.copied(), 0)
            });
            let typed = last.filter(|last| matches!(last.input, UserInput::KeyDown { .. }));
            let left = typed.map_or(Duration::ZERO, |last| {
                quiet.saturating_sub(now().saturating_duration_since(last.at))
            });
            if left.is_zero() || self.has_instructions() {
                return;
            }
            sleep(left).await;
        }
    }

    /// Whether they did anything since the last look.
    pub(crate) fn has_input(&self) -> bool {
        !self.guided().input.is_empty()
    }

    /// Whether they did something in an app since the last step was over. What
    /// comes up without that was brought up by the step.
    pub(crate) fn has_begun(&self) -> bool {
        self.guided().begun
    }

    /// A step is over, which was here until then, or the user has said that it
    /// goes on where they are. What they did before that has led to nothing
    /// else.
    pub(crate) fn starts_over(&self, step: Option<Rect>, until: Instant) {
        let mut guided = self.guided();
        guided.unseen = guided.unseen.filter(|at| *at > until);
        // The rest may be the next step already.
        guided.begun = guided.unseen.is_some()
            || guided
                .input
                .iter()
                .any(|event| begins_something_else(event, step));
        guided.again = step;
    }

    /// Whether they did something that no event told of, since the last step was
    /// over or since `after`.
    pub(crate) fn did_something_unseen(&self, after: Option<Instant>) -> bool {
        let unseen = self.guided().unseen;
        unseen.is_some_and(|at| after.is_none_or(|after| at > after))
    }

    /// Whatever comes up from now on, the step before has nothing to do with it.
    pub(crate) fn has_gone_elsewhere(&self) {
        self.guided().begun = true;
    }

    /// The system knows that somebody did something at this moment. If no event
    /// told of it, nobody knows what it was. `sees_a_window` if there is one in
    /// front: while the system asks for a permission it hides everything, and
    /// the answer belongs to the step that made it ask.
    pub(crate) fn last_used(&self, at: Option<Instant>, sees_a_window: bool) {
        let mut guided = self.guided();
        let was_hidden = std::mem::replace(&mut guided.hidden, !sees_a_window);
        if let Some(at) = at.filter(|at| *at > guided.accounted + TIME_TO_TELL) {
            guided.heard_of(at);
            if sees_a_window && !was_hidden {
                guided.unseen = Some(at);
                guided.begun = true;
            }
        }
    }

    /// Everything they did so far is in the picture that is taken next, or
    /// belongs to a step that is over.
    pub(crate) fn forget_input(&self) {
        let mut guided = self.guided();
        guided.input.clear();
        guided.typed_to_us = false;
    }

    /// A step is about to be shown. Whoever clicked the right thing before it
    /// was has done it all the same, but the keys and the wheel were about
    /// something else.
    pub(crate) fn forget_keys(&self) {
        self.guided().input.retain(|event| {
            matches!(
                event.input,
                UserInput::ButtonDown { .. } | UserInput::ButtonUp { .. }
            )
        });
    }

    /// Hands what they did since the last look to `judge`, which returns how
    /// many of the events it has used.
    pub(crate) fn with_input<T>(&self, judge: impl FnOnce(&[UserEvent]) -> (T, usize)) -> T {
        let mut guided = self.guided();
        let (verdict, used) = judge(&guided.input);
        let used = used.min(guided.input.len());
        guided.input.drain(..used);
        verdict
    }

    /// Whether they have said that this step is done. What they said before
    /// it was shown was about another one.
    pub(crate) fn takes_did_it(&self, shown: Instant) -> bool {
        let mut guided = self.guided();
        let said = guided
            .did_it
            .take()
            .filter(|at| *at >= shown + TIME_TO_SEE_IT);
        if let Some(at) = said {
            // Whatever they did before was this step. It takes a moment to
            // understand a word, and by now they may be at the next one.
            guided.input.retain(|event| event.at > at);
        }
        said.is_some()
    }

    /// How long there has been no sign of the user.
    pub(crate) fn alone_for(&self) -> Duration {
        now().saturating_duration_since(self.guided().last_sign)
    }

    fn guided(&self) -> MutexGuard<'_, Guided> {
        self.guided.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn cancel(&self) -> &CancellationToken {
        &self.cancel
    }

    /// Returns when the task has run for so long, or has waited so long for an
    /// answer. A pause does not count: somebody may have called. Nor does the time in which
    /// the clock is held.
    pub(crate) async fn until_it_has_run_for(&self, mut left: Duration) {
        loop {
            self.until_running().await;
            until(&self.clock_held, false).await;
            let since = now();
            let stands_still = async {
                tokio::select! {
                    () = until(&self.paused, true) => {}
                    () = until(&self.clock_held, true) => {}
                }
            };
            if timeout(left, stands_still).await.is_err() {
                return;
            }
            left = left.saturating_sub(now().saturating_duration_since(since));
        }
    }

    /// The user may take as long as they like to answer.
    pub(crate) fn hold_the_clock(&self) -> HeldClock<'_> {
        self.clock_held.send_replace(true);
        HeldClock(&self.clock_held)
    }

    pub(crate) async fn until_running(&self) {
        until(&self.paused, false).await;
    }

    pub(crate) async fn until_instructed(&self) {
        // Notified before, or for an instruction that was already taken.
        while self.queue().is_empty() {
            self.arrived.notified().await;
        }
    }

    pub(crate) fn has_instructions(&self) -> bool {
        !self.queue().is_empty()
    }

    pub(crate) fn take_instructions(&self) -> Vec<String> {
        self.queue().drain(..).collect()
    }

    fn queue(&self) -> MutexGuard<'_, VecDeque<String>> {
        self.instructions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether this is about something else than the step that was here.
fn begins_something_else(event: &UserEvent, step: Option<Rect>) -> bool {
    match event.input {
        UserInput::KeyDown { .. } => !event.in_our_window,
        // Not every system knows at once whose window a click went to.
        UserInput::ButtonDown { at, .. } => {
            (!event.in_our_window || !KNOWS_WHERE_CLICKS_GO)
                && !step.is_some_and(|step| step.contains(at))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use sky_platform::{MouseButton, Point};

    use super::*;

    const KEY: UserInput = UserInput::KeyDown {
        escape: false,
        switches: false,
    };
    const CLICK: UserInput = UserInput::ButtonDown {
        button: Some(MouseButton::Left),
        at: Point::new(1.0, 1.0),
    };

    fn does(session: &Session, input: UserInput, in_our_window: bool) {
        session.notice(UserEvent {
            input,
            in_our_window,
            at: Instant::now(),
        });
    }

    fn noticed(session: &Session) -> usize {
        session.with_input(|input| (input.len(), 0))
    }

    #[test]
    fn what_the_user_does_is_kept_until_the_next_look() {
        let session = Session::default();
        does(&session, CLICK, false);
        does(
            &session,
            UserInput::PointerMoved(Point::new(5.0, 5.0)),
            false,
        );
        does(&session, KEY, false);
        // Moving the mouse is no step.
        assert_eq!(noticed(&session), 2);
        assert!(!session.is_typing_to_us());
        // What was used is gone, and the rest is there for the next step.
        session.with_input(|_| ((), 1));
        assert_eq!(noticed(&session), 1);
        does(&session, KEY, true);
        assert!(session.is_typing_to_us());
        session.forget_input();
        assert_eq!(noticed(&session), 0);
        assert!(!session.is_typing_to_us());
    }

    #[test]
    fn what_came_last_is_kept() {
        let session = Session::default();
        // A long text, and then the click on Send.
        for _ in 0..2 * MOST_INPUT {
            does(&session, KEY, false);
        }
        does(&session, CLICK, false);
        assert_eq!(noticed(&session), MOST_INPUT);
        let last = session.with_input(|input| (input.last().copied(), 0));
        assert_eq!(last.unwrap().input, CLICK);

        // A long way down a page is one event, as recent as its last.
        let session = Session::default();
        for _ in 0..2 * MOST_INPUT {
            does(&session, UserInput::Wheel, false);
        }
        let before = Instant::now();
        does(&session, UserInput::Wheel, false);
        let (count, at) = session.with_input(|input| ((input.len(), input[0].at), 0));
        assert_eq!(count, 1);
        assert!(at >= before);
    }

    #[test]
    fn a_button_that_is_pressed_with_the_keyboard_is_not_typing() {
        for press in [Session::resume as fn(&Session), |session| {
            session.did_it(Instant::now())
        }] {
            let session = Session::default();
            does(&session, KEY, true);
            assert!(session.is_typing_to_us());
            press(&session);
            assert!(!session.is_typing_to_us());
        }
    }

    #[test]
    fn only_clicks_from_before_a_step_can_belong_to_it() {
        let session = Session::default();
        for input in [CLICK, KEY, UserInput::Wheel] {
            does(&session, input, false);
        }
        session.forget_keys();
        let left = session.with_input(|input| (input.to_vec(), 0));
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].input, CLICK);
    }

    #[test]
    fn nothing_is_noticed_while_paused() {
        let session = Session::default();
        session.pause();
        does(&session, CLICK, false);
        assert_eq!(noticed(&session), 0);
        session.resume();
        does(&session, CLICK, false);
        assert_eq!(noticed(&session), 1);
    }

    #[test]
    fn the_keys_of_the_talk_shortcut_are_no_step() {
        let session = Session::default();
        does(&session, CLICK, false);
        does(&session, KEY, false);
        session.talks(true);
        // Held down, a key comes again and again.
        does(&session, KEY, false);
        session.talks(false);
        assert_eq!(noticed(&session), 1);
        does(&session, KEY, false);
        assert_eq!(noticed(&session), 2);
    }

    #[test]
    fn did_it_is_about_the_step_that_could_be_seen() {
        let session = Session::default();
        let shown = Instant::now();
        let after = |ms| shown + Duration::from_millis(ms);
        // Said about the step before, and heard late.
        session.did_it(shown);
        assert!(!session.takes_did_it(shown));
        // The second half of a double click on the button.
        session.did_it(after(200));
        assert!(!session.takes_did_it(shown));
        session.did_it(after(900));
        assert!(session.takes_did_it(shown));
        // Once is once.
        assert!(!session.takes_did_it(shown));
    }

    #[test]
    fn what_came_before_did_it_belongs_to_that_step() {
        let session = Session::default();
        let shown = Instant::now();
        let after = |ms| shown + Duration::from_millis(ms);
        for (input, ms) in [(KEY, 500), (KEY, 900), (CLICK, 1500)] {
            session.notice(UserEvent {
                input,
                in_our_window: false,
                at: after(ms),
            });
        }
        // Said at 1000, and understood once the next control was clicked.
        session.did_it(after(1000));
        assert!(session.takes_did_it(shown));
        let left = session.with_input(|input| (input.to_vec(), 0));
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].input, CLICK);
    }
}
