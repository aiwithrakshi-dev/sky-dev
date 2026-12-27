//! Notices when the user wants to stop the agent or take over from it.

use std::time::{Duration, Instant};

use sky_platform::{Point, UserEvent, UserInput};

/// Two presses of Escape this close together stop everything.
const DOUBLE_PRESS: Duration = Duration::from_secs(1);
/// After using Sky-Dev's own windows, the pointer has to move away from them.
const GRACE: Duration = Duration::from_secs(2);
/// Bumping the desk moves the pointer a little. This far is on purpose.
const DELIBERATE: f64 = 40.0;
const MOVE_WINDOW: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    Stop,
    /// The user is doing something themselves.
    Pause,
}

/// Fed with everything the user does while a task runs.
#[derive(Debug, Default)]
pub struct TakeoverWatch {
    escape: Escape,
    /// When the user last used one of our windows.
    ours: Option<Instant>,
    /// Where and when the current movement began.
    movement: Option<(Point, Instant)>,
}

#[derive(Debug, Default)]
enum Escape {
    #[default]
    Idle,
    /// Down for the first time. Holding it repeats the key press.
    Down(Instant),
    /// Pressed and released once.
    Once(Instant),
}

impl TakeoverWatch {
    /// Call when the user starts, answers or continues a task, so that moving
    /// the pointer away afterwards does not count.
    pub fn used_our_window(&mut self, at: Instant) {
        self.ours = Some(at);
        self.movement = None;
    }

    pub fn react(&mut self, event: UserEvent) -> Option<Reaction> {
        let UserEvent {
            input,
            in_our_window,
            at,
        } = event;
        if self.is_second_escape(input, at) {
            return Some(Reaction::Stop);
        }
        if in_our_window {
            self.used_our_window(at);
            return None;
        }
        match input {
            // A single Escape may become a double one. Letting go of something
            // is the end of what was noticed before.
            UserInput::KeyUp { .. }
            | UserInput::KeyDown { escape: true, .. }
            | UserInput::ButtonUp { .. } => None,
            UserInput::KeyDown { escape: false, .. }
            | UserInput::ButtonDown { .. }
            | UserInput::Wheel => Some(Reaction::Pause),
            UserInput::PointerMoved(to) => self.is_deliberate(to, at).then_some(Reaction::Pause),
        }
    }

    fn is_second_escape(&mut self, input: UserInput, at: Instant) -> bool {
        let recent = |since: Instant| at.duration_since(since) <= DOUBLE_PRESS;
        match (input, &self.escape) {
            (UserInput::KeyDown { escape: true, .. }, Escape::Once(first)) if recent(*first) => {
                self.escape = Escape::Idle;
                return true;
            }
            // Still held.
            (UserInput::KeyDown { escape: true, .. }, Escape::Down(_)) => {}
            (UserInput::KeyDown { escape: true, .. }, _) => self.escape = Escape::Down(at),
            (UserInput::KeyUp { escape: true }, Escape::Down(first)) => {
                self.escape = Escape::Once(*first);
            }
            // Another key in between.
            (UserInput::KeyDown { escape: false, .. }, _) => self.escape = Escape::Idle,
            _ => {}
        }
        false
    }

    fn is_deliberate(&mut self, to: Point, at: Instant) -> bool {
        if self
            .ours
            .is_some_and(|ours| at.duration_since(ours) < GRACE)
        {
            return false;
        }
        match self.movement {
            Some((from, since)) if at.duration_since(since) <= MOVE_WINDOW => {
                (to.x - from.x).hypot(to.y - from.y) > DELIBERATE
            }
            _ => {
                self.movement = Some((to, at));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sky_platform::MouseButton;

    use super::*;

    const ESCAPE_DOWN: UserInput = UserInput::KeyDown {
        escape: true,
        switches: false,
    };
    const ESCAPE_UP: UserInput = UserInput::KeyUp { escape: true };
    const LETTER: UserInput = UserInput::KeyDown {
        escape: false,
        switches: false,
    };
    const CLICK: UserInput = UserInput::ButtonDown {
        button: Some(MouseButton::Left),
        at: Point::new(0.0, 0.0),
    };
    const RELEASE: UserInput = UserInput::ButtonUp {
        button: Some(MouseButton::Left),
        at: Point::new(0.0, 0.0),
    };

    fn moved(x: f64) -> UserInput {
        UserInput::PointerMoved(Point::new(x, 0.0))
    }

    /// Feeds events given in milliseconds, and returns the reactions.
    fn react(events: &[(u64, UserInput, bool)]) -> Vec<(u64, Reaction)> {
        let start = Instant::now();
        let mut watch = TakeoverWatch::default();
        events
            .iter()
            .filter_map(|(ms, input, in_our_window)| {
                let reaction = watch.react(UserEvent {
                    input: *input,
                    in_our_window: *in_our_window,
                    at: start + Duration::from_millis(*ms),
                })?;
                Some((*ms, reaction))
            })
            .collect()
    }

    #[test]
    fn escape_twice_stops() {
        for ours in [true, false] {
            let events = [
                (0, ESCAPE_DOWN, ours),
                (50, ESCAPE_UP, ours),
                (900, ESCAPE_DOWN, ours),
            ];
            assert_eq!(react(&events), [(900, Reaction::Stop)], "ours: {ours}");
        }
    }

    #[test]
    fn other_uses_of_escape_do_not_stop() {
        // Too slow, held down, and with another key in between.
        let slow = [
            (0, ESCAPE_DOWN, false),
            (50, ESCAPE_UP, false),
            (1100, ESCAPE_DOWN, false),
        ];
        let held = [
            (0, ESCAPE_DOWN, false),
            (500, ESCAPE_DOWN, false),
            (530, ESCAPE_DOWN, false),
        ];
        assert_eq!(react(&slow), []);
        assert_eq!(react(&held), []);
        let mixed = [
            (0, ESCAPE_DOWN, false),
            (50, ESCAPE_UP, false),
            (100, LETTER, false),
            (200, ESCAPE_DOWN, false),
        ];
        assert_eq!(react(&mixed), [(100, Reaction::Pause)]);
    }

    #[test]
    fn a_slow_double_press_can_still_be_completed() {
        let events = [
            (0, ESCAPE_DOWN, false),
            (50, ESCAPE_UP, false),
            (1100, ESCAPE_DOWN, false),
            (1150, ESCAPE_UP, false),
            (1400, ESCAPE_DOWN, false),
        ];
        assert_eq!(react(&events), [(1400, Reaction::Stop)]);
    }

    #[test]
    fn using_the_computer_pauses() {
        for input in [LETTER, CLICK, UserInput::Wheel] {
            assert_eq!(react(&[(0, input, false)]), [(0, Reaction::Pause)]);
            assert_eq!(react(&[(0, input, true)]), []);
        }
        // Something that was pressed before the task began.
        assert_eq!(react(&[(0, RELEASE, false)]), []);
    }

    #[test]
    fn small_and_slow_movements_do_not_pause() {
        assert_eq!(
            react(&[(0, moved(0.0), false), (100, moved(30.0), false)]),
            []
        );
        let drift: Vec<_> = (0..20)
            .map(|step| (step * 600, moved(step as f64 * 30.0), false))
            .collect();
        assert_eq!(react(&drift), []);
        assert_eq!(
            react(&[(0, moved(0.0), false), (100, moved(50.0), false)]),
            [(100, Reaction::Pause)]
        );
    }

    #[test]
    fn leaving_our_window_does_not_pause() {
        let events = [
            (0, CLICK, true),
            (100, moved(0.0), false),
            (300, moved(400.0), false),
            // Two seconds later it counts again.
            (2500, moved(400.0), false),
            (2600, moved(600.0), false),
        ];
        assert_eq!(react(&events), [(2600, Reaction::Pause)]);
    }
}
