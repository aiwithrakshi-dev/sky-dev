//! The user takes over from Sky-Dev, or is on the way to the agent to hold it.

use std::time::{Duration, Instant};

use sky_core::TakeoverWatch;
use sky_platform::{UserEvent, UserInput};

/// A hand that rests for so long has arrived where it wanted to go.
const REST: Duration = Duration::from_secs(1);
/// From the last of the way to the agent until the click on it.
const TIME_TO_CLICK: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub struct Takeover {
    pub watch: TakeoverWatch,
    /// When the user last did something in another app.
    pub last_use: Option<Instant>,
    /// The user pressed Pause.
    pub held: bool,
    pub stop_pressed: Option<Instant>,
    /// They have paused the task without a word, and the mouse has not rested since.
    way: Option<Way>,
}

#[derive(Debug, Clone, Copy)]
struct Way {
    /// When the mouse was last on it.
    last: Instant,
    /// A button was pressed at its end. A Mac does not tell at once whether that was on the
    /// agent. If they move on from there, it was not.
    is_over: bool,
}

impl Takeover {
    /// The user does something in another app. That pauses the task, unless it `is_paused`
    /// already.
    pub fn uses_the_computer(&mut self, event: UserEvent, is_paused: bool) {
        let UserEvent { input, at, .. } = event;
        self.last_use = Some(at);
        self.way = match (input, self.way) {
            _ if !is_paused => Some(Way {
                last: at,
                is_over: matches!(input, UserInput::ButtonDown { .. }),
            }),
            (UserInput::ButtonDown { .. }, Some(way)) => Some(Way {
                is_over: true,
                ..way
            }),
            (UserInput::PointerMoved(_), Some(way))
                if !way.is_over && at.saturating_duration_since(way.last) < REST =>
            {
                Some(Way { last: at, ..way })
            }
            // They have something to do there.
            _ => None,
        };
    }

    /// Whether they have only just come to the agent, and the task was paused by nothing
    /// but the way there. Whoever clicks then wants it to stay paused.
    pub fn came_to_hold_it(&self, now: Instant) -> bool {
        self.way
            .is_some_and(|way| now.saturating_duration_since(way.last) < TIME_TO_CLICK)
    }

    /// They have said themselves whether it is paused.
    pub fn decides(&mut self, held: bool) {
        self.held = held;
        self.way = None;
    }
}

#[cfg(test)]
mod tests {
    use sky_platform::{MouseButton, Point};

    use super::*;

    const MOVES: UserInput = UserInput::PointerMoved(Point::new(5.0, 5.0));
    const LETTER: UserInput = UserInput::KeyDown {
        escape: false,
        switches: false,
    };
    const PRESS: UserInput = UserInput::ButtonDown {
        button: Some(MouseButton::Left),
        at: Point::new(5.0, 5.0),
    };

    fn after(start: Instant, does: &[(u64, UserInput)]) -> Takeover {
        let mut takeover = Takeover::default();
        for (index, (ms, input)) in does.iter().enumerate() {
            let event = UserEvent {
                input: *input,
                in_our_window: false,
                at: start + Duration::from_millis(*ms),
            };
            // The first thing that they do pauses it.
            takeover.uses_the_computer(event, index > 0);
        }
        takeover
    }

    #[test]
    fn whoever_goes_to_the_agent_to_click_it_wants_to_hold_it() {
        let start = Instant::now();
        let (wheel, long_way) = (
            UserInput::Wheel,
            (0..10).map(|step| (step * 400, MOVES)).collect::<Vec<_>>(),
        );
        for (name, does, click, holds) in [
            ("straight there", vec![(0, MOVES), (300, MOVES)], 1200, true),
            // With a touchpad, from the other display.
            ("a long way", long_way, 5000, true),
            // On a Mac, the pointer was there already, and the click itself is seen first.
            ("the click itself", vec![(0, PRESS)], 100, true),
            (
                "the way and the click",
                vec![(0, MOVES), (1500, PRESS)],
                1600,
                true,
            ),
            // They have seen that it waits, and now it may go on.
            ("after a rest there", vec![(0, MOVES)], 2500, false),
            (
                "after a rest somewhere else",
                vec![(0, MOVES), (1500, MOVES), (1900, MOVES)],
                2000,
                false,
            ),
            // They were doing something themselves.
            (
                "after a click in an app",
                vec![(0, MOVES), (300, PRESS), (700, MOVES)],
                900,
                false,
            ),
            (
                "after a click in an app that has paused it",
                vec![(0, PRESS), (400, MOVES)],
                900,
                false,
            ),
            (
                "after a letter",
                vec![(0, MOVES), (500, LETTER)],
                900,
                false,
            ),
            (
                "after the wheel",
                vec![(0, MOVES), (300, wheel), (600, MOVES)],
                900,
                false,
            ),
            ("nothing has paused it", vec![], 100, false),
        ] {
            let takeover = after(start, &does);
            let click = start + Duration::from_millis(click);
            assert_eq!(takeover.came_to_hold_it(click), holds, "{name}");
        }
    }

    #[test]
    fn the_second_click_lets_it_go_on() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        for held in [true, false] {
            let mut takeover = after(start, &[(0, MOVES)]);
            assert!(takeover.came_to_hold_it(at(500)));
            takeover.decides(held);
            assert_eq!(takeover.held, held);
            assert!(!takeover.came_to_hold_it(at(600)));
            // Moving the mouse while it is paused begins nothing new.
            let event = UserEvent {
                input: MOVES,
                in_our_window: false,
                at: at(700),
            };
            takeover.uses_the_computer(event, true);
            assert!(!takeover.came_to_hold_it(at(800)));
            assert_eq!(takeover.last_use, Some(at(700)));
        }
    }
}
