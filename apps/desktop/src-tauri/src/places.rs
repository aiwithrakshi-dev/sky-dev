//! Where Sky-Dev's own windows are on a display: the round agent, the card that
//! belongs to it, and the small button that clears the screen.
//!
//! All lengths are in the same units, whichever those are. A `unit` is how many of
//! them one unit of a page is.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use sky_platform::Rect;

/// The sides of the agent's window while it sleeps or works, and while it talks with
/// the user. The page in Orb.tsx draws for exactly these.
const SMALL: f64 = 72.0;
const LARGE: f64 = 168.0;
/// Between the agent and the edges of the display.
const EDGE: f64 = 16.0;
/// Between the agent and its card.
const GAP: f64 = 8.0;
/// Around what the user has to see, for its frame and a few words.
const ROOM: f64 = 24.0;
/// Of a display. Nothing this large can be kept free, and it does not have to be.
const MOST: f64 = 0.4;

/// Where the agent is on its display.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Seat {
    /// Small, in the corner at the bottom where people look for such things.
    #[default]
    Right,
    /// Small, in the other corner, if something in that one has to be seen.
    Left,
    /// Large, at the bottom in the middle.
    Middle,
}

/// Where the user wants the agent while it talks with them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// It comes to the middle, and works from the corner.
    #[default]
    Middle,
    /// It stays in this corner.
    Right,
    Left,
}

impl Place {
    /// The corner that it works from, and sleeps in.
    const fn corner(self) -> Seat {
        match self {
            Self::Middle | Self::Right => Seat::Right,
            Self::Left => Seat::Left,
        }
    }
}

/// What decides where the agent belongs.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    /// A task runs, and does not ask anything.
    pub works: bool,
    /// It waits until the user has done something in their app, such as signing in.
    pub is_up_to_them: bool,
    /// What the last task has explained is still on the screen.
    pub explains: bool,
    pub is_awake: bool,
    /// The user wants to see it while it sleeps.
    pub shows_asleep: bool,
    pub place: Place,
}

impl Moment {
    /// The corner for the agent, if it was in this one until now. It may have made way for
    /// what a task shows, or has left. Once that is gone, it goes back to its usual one.
    pub fn corner(self, before: Seat) -> Seat {
        if (self.works || self.is_up_to_them) == self.explains {
            self.place.corner()
        } else {
            before
        }
    }

    /// Where the agent should be. `None` if it is not to be seen.
    pub fn seat(self, corner: Seat) -> Option<Seat> {
        // In the middle it would lie over what they are to use.
        let stays_aside = self.works || self.is_up_to_them;
        let talks = self.is_awake && !stays_aside;
        if talks && self.place == Place::Middle {
            return Some(Seat::Middle);
        }
        (talks || stays_aside || self.shows_asleep).then_some(corner)
    }
}

/// The part of a display that windows can use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub area: Rect,
    pub unit: f64,
}

impl Seat {
    pub const fn is_large(self) -> bool {
        matches!(self, Self::Middle)
    }

    /// The window of the agent.
    pub fn agent(self, room: Room) -> Rect {
        let Room { area, unit } = room;
        let (side, edge) = (self.side() * unit, EDGE * unit);
        let x = match self {
            Self::Left => area.x + edge,
            Self::Middle => area.x + (area.width - side) / 2.0,
            Self::Right => area.x + area.width - edge - side,
        };
        Rect::new(x, area.y + area.height - edge - side, side, side)
    }

    pub const fn side(self) -> f64 {
        if self.is_large() { LARGE } else { SMALL }
    }

    /// The window of the agent right before it flies to a seat on the display `to`: as
    /// large as it is going to be, with its upper left corner still where it is. So its
    /// size is in the unit of the display that it leaves. Windows changes that by itself
    /// when it comes to one with other scaling.
    pub fn grown(self, from: Rect, rooms: &[Room], to: Room) -> Rect {
        let unit = room_of(from, rooms).unwrap_or(to).unit;
        let side = self.side() * unit;
        Rect::new(from.x, from.y, side, side)
    }

    /// The window of a card with this width and height, in units of its page. Its lower
    /// edge is always at the same place, and it is no larger than the display.
    pub fn card(self, (width, height): (f64, f64), room: Room) -> Rect {
        let Room { area, unit } = room;
        let edge = EDGE * unit;
        let bottom = self.agent(room).y - GAP * unit;
        let width = (width * unit).min(area.width);
        let height = (height * unit).min(bottom - area.y);
        let x = match self {
            Self::Left => area.x + edge,
            Self::Middle => area.x + (area.width - width) / 2.0,
            Self::Right => area.x + area.width - edge - width,
        };
        let x = x.min(area.x + area.width - width).max(area.x);
        Rect::new(x, bottom - height, width, height)
    }

    /// The corner from which the agent and its card cover the least of what the user has
    /// to see. The last of that is what they are to use, and matters more than the others
    /// together. Stays where it is if the other corner is no better. It leaves the middle
    /// only if it covers that very thing: whoever it talks with looks at it.
    #[must_use]
    pub fn clear_of(self, seen: &[Rect], card: Option<(f64, f64)>, room: Room) -> Self {
        let is_large =
            |seen: &Rect| seen.width * seen.height > room.area.width * room.area.height * MOST;
        let around = ROOM * room.unit;
        let covers = |seat: Self, seen: &Rect| {
            let with_room = Rect::new(
                seen.x - around,
                seen.y - around,
                seen.width + 2.0 * around,
                seen.height + 2.0 * around,
            );
            let card = card.map(|size| seat.card(size, room));
            let mut ours = card.into_iter().chain([seat.agent(room)]);
            !is_large(seen) && ours.any(|ours| overlap(ours, with_room))
        };
        let harm = |seat: Self| {
            let last = seen.last().is_some_and(|last| covers(seat, last));
            let all = seen.iter().filter(|seen| covers(seat, seen)).count();
            (last, all)
        };
        let better = |one: Self, other: Self| if harm(other) < harm(one) { other } else { one };
        match self {
            Self::Right => better(self, Self::Left),
            Self::Left => better(self, Self::Right),
            Self::Middle if harm(self).0 => better(Self::Right, Self::Left),
            Self::Middle => self,
        }
    }
}

/// The display that a window is on. `None` if that is gone.
pub fn room_of(window: Rect, rooms: &[Room]) -> Option<Room> {
    let is_on = |room: &&Room| room.area.contains(window.center());
    rooms.iter().find(is_on).copied()
}

/// How the agent goes from one place to another.
#[derive(Debug, Clone, Copy)]
pub struct Flight {
    pub from: Rect,
    pub to: Rect,
    pub time: Duration,
}

impl Flight {
    /// The upper left corner after this long.
    pub fn at(&self, passed: Duration) -> (f64, f64) {
        let part = if self.time.is_zero() {
            1.0
        } else {
            (passed.as_secs_f64() / self.time.as_secs_f64()).min(1.0)
        };
        let way = eased(part);
        let between = |from: f64, to: f64| from + (to - from) * way;
        (
            between(self.from.x, self.to.x),
            between(self.from.y, self.to.y),
        )
    }
}

/// The curve cubic-bezier(0.55, 0.55, 0, 1): fast at the beginning, and then a long
/// soft landing. The page changes the size of the agent along the same one.
fn eased(part: f64) -> f64 {
    const X: (f64, f64) = (0.55, 0.0);
    const Y: (f64, f64) = (0.55, 1.0);
    let curve = |(one, two): (f64, f64), at: f64| {
        let rest = 1.0 - at;
        3.0 * rest * rest * at * one + 3.0 * rest * at * at * two + at * at * at
    };
    if part <= 0.0 || part >= 1.0 {
        return part.clamp(0.0, 1.0);
    }
    // Along the curve, x only grows, so halving finds the place.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if curve(X, middle) < part {
            low = middle;
        } else {
            high = middle;
        }
    }
    curve(Y, (low + high) / 2.0)
}

/// Where a window goes that was put away, if it may not stay where it is. One
/// that is on none of these displays any more goes to the first one, in the
/// middle. `have_changed` says that the displays are others than they were then:
/// one that is partly on a display goes onto all of it. Otherwise that is where
/// the user wants it.
#[must_use]
pub fn brought_back(window: Rect, displays: &[Rect], have_changed: bool) -> Option<Rect> {
    let main = displays.first()?;
    let seen = |display: &&Rect| {
        let part = window.within(display);
        part.width * part.height
    };
    let on_it = displays.iter().filter(|display| overlap(window, **display));
    if let Some(display) = on_it.max_by(|one, other| seen(one).total_cmp(&seen(other))) {
        let onto =
            |at: f64, length: f64, start: f64, room: f64| at.min(start + room - length).max(start);
        let there = Rect {
            x: onto(window.x, window.width, display.x, display.width),
            y: onto(window.y, window.height, display.y, display.height),
            ..window
        };
        return (have_changed && there != window).then_some(there);
    }
    let middle = |start: f64, room: f64, length: f64| start + (room - length).max(0.0) / 2.0;
    Some(Rect {
        x: middle(main.x, main.width, window.width),
        y: middle(main.y, main.height, window.height),
        ..window
    })
}

/// Where the small button goes that clears the screen. The bottom of a display,
/// in the middle, is in the way of the least. If something is there that has to be
/// seen, or a window of our own, it goes to the top or to one side.
#[must_use]
pub fn for_button(display: Rect, size: (f64, f64), margin: f64, taken: &[Rect]) -> Rect {
    let (width, height) = size;
    let room = display.width - width;
    let (top, bottom) = (margin, display.height - margin - height);
    let at = |x: f64, y: f64| Rect::new(display.x + x, display.y + y, width, height);
    let places = [
        at(room / 2.0, bottom),
        at(room / 2.0, top),
        at(margin, bottom),
        at(room - margin, bottom),
        at(margin, top),
        at(room - margin, top),
    ];
    places
        .into_iter()
        .find(|place| !taken.iter().any(|taken| overlap(*place, *taken)))
        .unwrap_or(places[0])
}

pub fn overlap(one: Rect, other: Rect) -> bool {
    one.x < other.x + other.width
        && other.x < one.x + one.width
        && one.y < other.y + other.height
        && other.y < one.y + one.height
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAY: Rect = Rect::new(0.0, 0.0, 1920.0, 1040.0);
    const HERE: Room = Room {
        area: DISPLAY,
        unit: 1.0,
    };

    #[test]
    fn the_agent_is_in_a_corner_or_in_the_middle() {
        for (seat, area) in [
            (Seat::Right, Rect::new(1832.0, 952.0, 72.0, 72.0)),
            (Seat::Left, Rect::new(16.0, 952.0, 72.0, 72.0)),
            (Seat::Middle, Rect::new(876.0, 856.0, 168.0, 168.0)),
        ] {
            assert_eq!(seat.agent(HERE), area, "{seat:?}");
        }
        // On a display to the left of the main one, at 150 percent.
        let there = Room {
            area: Rect::new(-2880.0, 0.0, 2880.0, 1560.0),
            unit: 1.5,
        };
        assert_eq!(
            Seat::Right.agent(there),
            Rect::new(-132.0, 1428.0, 108.0, 108.0)
        );
    }

    #[test]
    fn the_card_grows_upwards_from_the_agent() {
        for (seat, height, card) in [
            (Seat::Right, 100.0, Rect::new(1424.0, 844.0, 480.0, 100.0)),
            (Seat::Right, 400.0, Rect::new(1424.0, 544.0, 480.0, 400.0)),
            (Seat::Left, 100.0, Rect::new(16.0, 844.0, 480.0, 100.0)),
            (Seat::Middle, 100.0, Rect::new(720.0, 748.0, 480.0, 100.0)),
            // No higher than there is room.
            (Seat::Middle, 5000.0, Rect::new(720.0, 0.0, 480.0, 848.0)),
        ] {
            assert_eq!(seat.card((480.0, height), HERE), card, "{seat:?}, {height}");
        }
        // Large text on a small display.
        let small = Room {
            area: Rect::new(0.0, 0.0, 800.0, 560.0),
            unit: 2.0,
        };
        for seat in [Seat::Right, Seat::Left, Seat::Middle] {
            let card = seat.card((480.0, 300.0), small);
            assert_eq!((card.x, card.width, card.y), (0.0, 800.0, 0.0), "{seat:?}");
        }
    }

    #[test]
    fn the_agent_goes_to_the_other_corner_when_it_is_in_the_way() {
        let card = Some((480.0, 200.0));
        let at = |x, y| Rect::new(x, y, 80.0, 20.0);
        let (right, left) = (at(1840.0, 980.0), at(30.0, 980.0));
        for (name, before, card, seen, after) in [
            (
                "under the agent",
                Seat::Right,
                None,
                vec![right],
                Seat::Left,
            ),
            (
                "just above it",
                Seat::Right,
                None,
                vec![at(1840.0, 910.0)],
                Seat::Left,
            ),
            (
                "well above it",
                Seat::Right,
                None,
                vec![at(1840.0, 800.0)],
                Seat::Right,
            ),
            (
                "under the card",
                Seat::Right,
                card,
                vec![at(1500.0, 800.0)],
                Seat::Left,
            ),
            (
                "elsewhere",
                Seat::Right,
                card,
                vec![at(900.0, 500.0)],
                Seat::Right,
            ),
            (
                "under it on the left",
                Seat::Left,
                None,
                vec![left],
                Seat::Right,
            ),
            ("nothing", Seat::Left, card, vec![], Seat::Left),
            // What they are to use comes first, and then how many there are.
            (
                "in both corners",
                Seat::Right,
                None,
                vec![right, left],
                Seat::Right,
            ),
            (
                "the other way round",
                Seat::Right,
                None,
                vec![left, right],
                Seat::Left,
            ),
            (
                "most of the display",
                Seat::Right,
                card,
                vec![Rect::new(0.0, 60.0, 1920.0, 960.0)],
                Seat::Right,
            ),
            // Whoever it talks with looks at it, but not if it asks about something there.
            (
                "beside the middle",
                Seat::Middle,
                card,
                vec![at(900.0, 700.0), at(300.0, 700.0)],
                Seat::Middle,
            ),
            (
                "in the middle",
                Seat::Middle,
                card,
                vec![at(900.0, 700.0)],
                Seat::Right,
            ),
            (
                "in the middle, and there before",
                Seat::Middle,
                card,
                vec![right, at(900.0, 700.0)],
                Seat::Left,
            ),
        ] {
            assert_eq!(before.clear_of(&seen, card, HERE), after, "{name}");
        }
    }

    #[test]
    fn it_stays_out_of_the_way_for_as_long_as_there_is_something_to_see() {
        use Seat::{Left, Middle, Right};
        // It has made way to the left corner. What it does now: it works, something
        // explained is still there, it is awake, and it is shown while it sleeps.
        // Whoever has to sign in themselves is not in its way either.
        let waits = Moment {
            works: false,
            is_up_to_them: true,
            explains: false,
            is_awake: true,
            shows_asleep: false,
            place: Place::Middle,
        };
        assert_eq!(waits.corner(Left), Left);
        assert_eq!(waits.seat(Left), Some(Left));
        for (name, [works, explains, is_awake, shows_asleep], corner, seat) in [
            ("works", [true, false, true, true], Left, Some(Left)),
            (
                "has explained",
                [false, true, true, true],
                Left,
                Some(Middle),
            ),
            // The frame around that control stays for up to two minutes.
            (
                "falls asleep then",
                [false, true, false, true],
                Left,
                Some(Left),
            ),
            ("is done", [false, false, false, true], Right, Some(Right)),
            (
                "asks something",
                [false, false, true, true],
                Right,
                Some(Middle),
            ),
            // That one has nothing to do with what the last one has explained.
            (
                "begins the next task",
                [true, true, true, true],
                Right,
                Some(Right),
            ),
            (
                "sleeps out of sight",
                [false, false, false, false],
                Right,
                None,
            ),
            (
                "works out of its sleep",
                [true, false, false, false],
                Left,
                Some(Left),
            ),
        ] {
            let now = Moment {
                works,
                is_up_to_them: false,
                explains,
                is_awake,
                shows_asleep,
                place: Place::Middle,
            };
            assert_eq!(now.corner(Left), corner, "{name}");
            assert_eq!(now.seat(corner), seat, "{name}");
        }
    }

    #[test]
    fn it_talks_from_the_corner_that_the_user_has_chosen() {
        for (place, before, corner) in [
            (Place::Right, Seat::Left, Seat::Right),
            (Place::Left, Seat::Right, Seat::Left),
        ] {
            let now = Moment {
                works: false,
                is_up_to_them: false,
                explains: false,
                is_awake: true,
                shows_asleep: false,
                place,
            };
            assert_eq!(now.corner(before), corner);
            assert_eq!(now.seat(corner), Some(corner));
            // While it works, it still makes way for what has to be seen.
            let works = Moment { works: true, ..now };
            assert_eq!(works.corner(before), before);
            let sleeps = Moment {
                is_awake: false,
                ..now
            };
            assert_eq!(sleeps.seat(corner), None);
        }
    }

    #[test]
    fn it_flies_fast_and_lands_softly() {
        let flight = Flight {
            from: Rect::new(1832.0, 952.0, 168.0, 168.0),
            to: Rect::new(876.0, 856.0, 168.0, 168.0),
            time: Duration::from_millis(333),
        };
        let at = |ms| flight.at(Duration::from_millis(ms));
        assert_eq!(at(0), (1832.0, 952.0));
        assert_eq!(at(333), (876.0, 856.0));
        assert_eq!(at(9000), (876.0, 856.0));
        let way: Vec<f64> = (0..=333).step_by(9).map(|ms| at(ms).0).collect();
        assert!(way.is_sorted_by(|one, next| one >= next), "{way:?}");
        // Half of the time is much more than half of the way.
        assert!(eased(0.5) > 0.8, "{}", eased(0.5));
        // The first moments are as fast as the curve says: a straight line begins.
        assert!((eased(0.05) - 0.05).abs() < 0.01, "{}", eased(0.05));
        // Somebody wants nothing to move.
        let still = Flight {
            time: Duration::ZERO,
            ..flight
        };
        assert_eq!(still.at(Duration::ZERO), (876.0, 856.0));
    }

    #[test]
    fn all_of_the_agent_is_seen_on_its_way_to_another_display() {
        let at = |x: f64, width: f64, unit: f64| Room {
            area: Rect::new(x, 0.0, width, 1000.0),
            unit,
        };
        // A laptop at 200 percent, and a second display beside it at 100 percent.
        let (laptop, second) = (at(0.0, 2880.0, 2.0), at(2880.0, 1920.0, 1.0));
        let rooms = [laptop, second];
        for (name, from, to, side) in [
            // Windows makes 168 of it when it crosses over, which is right there.
            ("to the one with smaller units", laptop, second, 336.0),
            ("to the one with larger units", second, laptop, 168.0),
            ("on the same one", laptop, laptop, 336.0),
        ] {
            let corner = Seat::Right.agent(from);
            assert_eq!(
                Seat::Middle.grown(corner, &rooms, to),
                Rect::new(corner.x, corner.y, side, side),
                "{name}"
            );
        }
        // The one that it was on has just been unplugged.
        let corner = Seat::Right.agent(at(9000.0, 1920.0, 1.0));
        assert_eq!(room_of(corner, &rooms), None);
        assert_eq!(Seat::Middle.grown(corner, &rooms, laptop).width, 336.0);
    }

    #[test]
    fn the_small_button_stands_on_nothing_that_is_marked() {
        let place = |taken: &[Rect]| {
            let at = for_button(DISPLAY, (168.0, 60.0), 12.0, taken);
            (at.x, at.y)
        };
        assert_eq!(place(&[]), (876.0, 968.0));
        assert_eq!(place(&[Seat::Middle.agent(HERE)]), (876.0, 12.0));
        // In the corners it does not mind.
        assert_eq!(place(&[Seat::Right.agent(HERE)]), (876.0, 968.0));
        let middle = Rect::new(800.0, 0.0, 300.0, 1040.0);
        assert_eq!(place(&[middle]), (12.0, 968.0));
        assert_eq!(place(&[middle, Seat::Left.agent(HERE)]), (1740.0, 968.0));
        // There is no better place.
        assert_eq!(place(&[DISPLAY]), (876.0, 968.0));
    }

    #[test]
    fn a_window_comes_back_from_a_display_that_is_gone() {
        let left = Rect::new(-1280.0, 0.0, 1280.0, 720.0);
        let at = |x, y| Rect::new(x, y, 640.0, 80.0);
        let back = |window| brought_back(window, &[DISPLAY, left], true);
        for gone in [at(2558.0, 24.0), at(638.0, 1284.0), at(-2000.0, 100.0)] {
            assert_eq!(back(gone), Some(at(640.0, 480.0)));
        }
        // On another display, it is where the user wants it.
        assert_eq!(back(at(-900.0, 24.0)), None);
        // Half off one as well, unless that one was larger when it was put there.
        let half = at(1800.0, 24.0);
        assert_eq!(brought_back(half, &[DISPLAY], false), None);
        assert_eq!(back(half), Some(at(1280.0, 24.0)));
        assert_eq!(back(at(-1500.0, 700.0)), Some(at(-1280.0, 640.0)));
        // Most of it counts.
        assert_eq!(back(at(-400.0, 24.0)), Some(at(-640.0, 24.0)));
        // Something larger than the display begins at its beginning.
        let large = Rect::new(5000.0, 0.0, 4000.0, 2000.0);
        assert_eq!(back(large), Some(Rect::new(0.0, 0.0, 4000.0, 2000.0)));
        assert_eq!(brought_back(large, &[], true), None);
    }
}
