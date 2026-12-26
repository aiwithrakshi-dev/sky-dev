//! What a picture of a display may show, worked out from the windows on it.

use std::{
    mem,
    time::{Duration, Instant},
};

use crate::Rect;

/// Windows fade in and out, or fly from and to the taskbar, for at most so long. A
/// picture taken meanwhile shows what is behind them, or what is no longer there.
const FADE: Duration = Duration::from_millis(300);

/// A window as it is on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    /// The number that the system gives it.
    pub window: u64,
    pub area: Rect,
    pub may_be_seen: bool,
    /// People work in it. Others only show something, and many of them nothing
    /// at all.
    pub is_for_people: bool,
    /// Nothing behind it shines through.
    pub is_solid: bool,
    /// How long it may still take until it is there, or gone, for good.
    pub fades_for: Duration,
}

/// What a picture shows in a part of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// What is there.
    Screen,
    Black,
    /// What the own picture of a window shows, by the number of that window.
    /// Nothing else can ever be seen in it.
    Window(u64),
}

/// What a picture of a display may show.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// From back to front.
    pub parts: Vec<(Rect, Part)>,
    /// How long to wait for windows that fade in or out.
    pub wait: Duration,
}

impl Scene {
    /// `windows` are those on the screen, from back to front. `ground` is for
    /// what belongs to none of them.
    #[must_use]
    pub fn new(display: Rect, ground: Part, windows: &[Layer]) -> Self {
        let mut wait = Duration::ZERO;
        let mut parts = vec![(display, ground)];
        // The same as if there were no overlays that must not be seen.
        let mut plain = parts.clone();
        for (index, window) in windows.iter().enumerate() {
            let area = window.area.within(&display);
            if !area.has_size() {
                continue;
            }
            if !window.may_be_seen {
                if window.is_for_people {
                    // It may still be on its way from the taskbar, or to it.
                    wait = wait.max(window.fades_for);
                    parts.push((area, Part::Black));
                    plain.push((area, Part::Black));
                } else {
                    // Whoever works in the window behind it hardly sees it.
                    parts.extend(behind(area, &windows[..index]));
                }
                continue;
            }
            // Otherwise it covers something that must not be seen.
            if shows_all_of(&parts, area) {
                continue;
            }
            if window.is_solid && window.fades_for.is_zero() {
                parts.push((area, Part::Screen));
                plain.push((area, Part::Screen));
            } else if window.is_for_people {
                parts.push((area, Part::Window(window.window)));
                plain.push((area, Part::Window(window.window)));
            } else if let Some((place, Part::Screen)) = front(&plain, area) {
                // A menu in front of an overlay. Behind it, there is only the
                // window that it belongs to.
                parts.push((area.within(place), Part::Screen));
            } else if window.is_solid {
                wait = wait.max(window.fades_for);
            }
        }
        Self { parts, wait }
    }

    /// The windows whose own pictures are needed.
    pub fn windows(&self) -> impl Iterator<Item = u64> {
        self.parts.iter().filter_map(|(_, part)| match part {
            Part::Window(window) => Some(*window),
            Part::Screen | Part::Black => None,
        })
    }
}

/// The part that is in front in an area, or in some of it.
fn front(parts: &[(Rect, Part)], area: Rect) -> Option<&(Rect, Part)> {
    let mut front_first = parts.iter().rev();
    front_first.find(|(place, _)| place.within(&area).has_size())
}

/// Whether an area can be seen anyway, whatever comes over it.
fn shows_all_of(parts: &[(Rect, Part)], area: Rect) -> bool {
    front(parts, area)
        .is_some_and(|(place, part)| *part == Part::Screen && area.within(place) == area)
}

/// What an overlay lies over, from back to front: the windows behind it as they
/// are without it.
fn behind(area: Rect, windows: &[Layer]) -> Vec<(Rect, Part)> {
    let mut parts: Vec<(Rect, Part)> = Vec::new();
    for window in windows.iter().rev().filter(|window| window.is_for_people) {
        let place = window.area.within(&area);
        let is_covered = |(front, _): &(Rect, Part)| place.within(front) == place;
        if !place.has_size() || parts.iter().any(is_covered) {
            continue;
        }
        let part = if window.may_be_seen {
            Part::Window(window.window)
        } else {
            Part::Black
        };
        parts.push((place, part));
        if place == area {
            break;
        }
    }
    // Nobody knows what is there without a window.
    parts.push((area, Part::Black));
    parts.reverse();
    parts
}

/// Remembers the windows, to know which of them have just come, gone or moved.
#[derive(Debug, Default)]
pub struct Stage {
    /// Those of the last look, and since when they are where they are.
    there: Vec<(Layer, Instant)>,
    /// Those that must not be seen and are no longer there, and since when.
    gone: Vec<(Layer, Instant)>,
}

impl Stage {
    pub const fn new() -> Self {
        Self {
            there: Vec::new(),
            gone: Vec::new(),
        }
    }

    /// Notes which windows are there now, and adds what may still be on the
    /// screen of those that have gone. Returns how long that may last.
    pub fn look(&mut self, windows: &mut Vec<Layer>, now: Instant) -> Duration {
        let is_same =
            |one: &Layer, other: &Layer| one.window == other.window && one.area == other.area;
        let before = mem::take(&mut self.there);
        for window in windows.iter_mut() {
            let since = before
                .iter()
                .find(|(known, _)| is_same(known, window))
                .map_or(now, |(_, since)| *since);
            self.there.push((*window, since));
            window.fades_for = left(since, now);
        }
        let gone = before.into_iter().filter(|(known, _)| {
            !known.may_be_seen && !windows.iter().any(|window| is_same(known, window))
        });
        self.gone.extend(gone.map(|(known, _)| (known, now)));
        self.gone.retain(|(_, since)| !left(*since, now).is_zero());
        windows.extend(self.gone.iter().map(|(known, since)| Layer {
            fades_for: left(*since, now),
            ..*known
        }));
        let all_left = self.gone.iter().map(|(_, since)| left(*since, now));
        all_left.max().unwrap_or_default()
    }
}

fn left(since: Instant, now: Instant) -> Duration {
    FADE.saturating_sub(now.saturating_duration_since(since))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0.0, 0.0, 100.0, 100.0);
    const NOTHING: Duration = Duration::ZERO;

    /// A window that people work in, and that may be seen.
    fn window(window: u64, area: (f64, f64, f64, f64)) -> Layer {
        Layer {
            window,
            area: Rect::new(area.0, area.1, area.2, area.3),
            may_be_seen: true,
            is_for_people: true,
            is_solid: true,
            fades_for: NOTHING,
        }
    }

    fn hidden(number: u64, area: (f64, f64, f64, f64)) -> Layer {
        Layer {
            may_be_seen: false,
            ..window(number, area)
        }
    }

    /// Nobody works in it, and what is behind it shines through.
    fn glass(layer: Layer) -> Layer {
        Layer {
            is_for_people: false,
            is_solid: false,
            ..layer
        }
    }

    /// What a picture shows at a point: the last part that has it decides.
    fn at(scene: &Scene, x: f64, y: f64) -> Part {
        let point = crate::Point::new(x, y);
        let is_there = |(place, _): &&(Rect, Part)| place.contains(point);
        let part = scene.parts.iter().rev().find(is_there);
        part.map_or(Part::Black, |(_, part)| *part)
    }

    const ALL: (f64, f64, f64, f64) = (0.0, 0.0, 100.0, 100.0);
    const LEFT: (f64, f64, f64, f64) = (0.0, 0.0, 50.0, 100.0);
    const MIDDLE: (f64, f64, f64, f64) = (25.0, 25.0, 50.0, 50.0);

    #[test]
    fn a_hidden_app_is_black_only_where_it_can_be_seen() {
        let scene = |windows: &[Layer]| Scene::new(SCREEN, Part::Screen, windows);
        // Everything is open at its largest, as many people have it.
        let covered = scene(&[hidden(1, ALL), window(2, ALL)]);
        assert_eq!(at(&covered, 50.0, 50.0), Part::Screen);
        let in_front = scene(&[window(2, ALL), hidden(1, ALL)]);
        assert_eq!(at(&in_front, 50.0, 50.0), Part::Black);

        let half = scene(&[hidden(1, ALL), window(2, LEFT)]);
        assert_eq!(at(&half, 20.0, 50.0), Part::Screen);
        assert_eq!(at(&half, 80.0, 50.0), Part::Black);

        // Without one, nothing changes.
        let ordinary = scene(&[window(1, MIDDLE), window(2, LEFT)]);
        assert_eq!(ordinary.parts, [(SCREEN, Part::Screen)]);
        // It is on another display.
        let elsewhere = scene(&[hidden(1, (100.0, 0.0, 100.0, 100.0))]);
        assert_eq!(elsewhere.parts, [(SCREEN, Part::Screen)]);
    }

    #[test]
    fn what_shines_through_a_window_is_not_seen() {
        let clear = Layer {
            is_solid: false,
            ..window(2, ALL)
        };
        let scene = Scene::new(SCREEN, Part::Screen, &[hidden(1, MIDDLE), clear]);
        assert_eq!(at(&scene, 50.0, 50.0), Part::Window(2));
        // With nothing behind it that must not be seen, it is as it is.
        let alone = Scene::new(SCREEN, Part::Screen, &[clear]);
        assert_eq!(at(&alone, 50.0, 50.0), Part::Screen);
        // A drawing over a hidden app shows both of them.
        let drawing = glass(window(3, MIDDLE));
        let scene = Scene::new(SCREEN, Part::Screen, &[hidden(1, ALL), drawing]);
        assert_eq!(at(&scene, 50.0, 50.0), Part::Black);
    }

    #[test]
    fn in_private_mode_only_the_windows_of_one_app_are_seen() {
        let menu = Layer {
            is_for_people: false,
            ..window(3, (40.0, 0.0, 30.0, 30.0))
        };
        let windows = [hidden(1, ALL), window(2, LEFT), menu];
        let scene = Scene::new(SCREEN, Part::Black, &windows);
        assert_eq!(at(&scene, 10.0, 50.0), Part::Screen);
        assert_eq!(at(&scene, 60.0, 10.0), Part::Screen);
        assert_eq!(at(&scene, 60.0, 50.0), Part::Black);
        // The desktop, without any window.
        let empty = Scene::new(SCREEN, Part::Black, &[]);
        assert_eq!(at(&empty, 50.0, 50.0), Part::Black);
    }

    #[test]
    fn an_overlay_does_not_hide_the_app_behind_it() {
        let overlay = glass(hidden(9, MIDDLE));
        let scene = Scene::new(SCREEN, Part::Black, &[window(1, ALL), overlay]);
        assert_eq!(at(&scene, 50.0, 50.0), Part::Window(1));
        assert_eq!(scene.windows().collect::<Vec<_>>(), [1]);

        // It also lies over a bit of the taskbar, and over windows that nobody
        // can see behind the first one.
        let bar = hidden(8, (0.0, 70.0, 100.0, 30.0));
        let page = window(1, (0.0, 0.0, 100.0, 70.0));
        let covered = [2, 3].map(|number| window(number, (0.0, 0.0, 100.0, 70.0)));
        let windows = [&covered[..], &[page, bar, overlay]].concat();
        let scene = Scene::new(SCREEN, Part::Black, &windows);
        assert_eq!(at(&scene, 50.0, 50.0), Part::Window(1));
        assert_eq!(at(&scene, 50.0, 72.0), Part::Black);
        assert_eq!(scene.windows().collect::<Vec<_>>(), [1]);

        // Behind it is another one that must not be seen, or nothing at all.
        for behind in [vec![window(1, ALL), hidden(2, ALL)], Vec::new()] {
            let windows = [behind, vec![overlay]].concat();
            let scene = Scene::new(SCREEN, Part::Screen, &windows);
            assert_eq!(at(&scene, 50.0, 50.0), Part::Black);
        }
        // Somebody works in this one: it is really there, and black.
        let other = [window(1, ALL), hidden(9, MIDDLE)];
        let scene = Scene::new(SCREEN, Part::Screen, &other);
        assert_eq!(at(&scene, 50.0, 50.0), Part::Black);
    }

    #[test]
    fn a_menu_is_seen_in_front_of_an_overlay() {
        // Browsers draw their menus so that nobody can tell what is solid.
        let menu = glass(window(5, (30.0, 30.0, 40.0, 60.0)));
        let overlay = glass(hidden(9, MIDDLE));
        let windows = [window(1, (0.0, 0.0, 100.0, 80.0)), overlay, menu];
        let scene = Scene::new(SCREEN, Part::Black, &windows);
        assert_eq!(at(&scene, 50.0, 50.0), Part::Screen);
        assert_eq!(at(&scene, 27.0, 50.0), Part::Window(1));
        // Beyond its own app, nobody knows what shines through it.
        assert_eq!(at(&scene, 50.0, 85.0), Part::Black);

        // Something else may shine through this one.
        let windows = [hidden(1, ALL), overlay, menu];
        let scene = Scene::new(SCREEN, Part::Screen, &windows);
        assert_eq!(at(&scene, 50.0, 50.0), Part::Black);
    }

    #[test]
    fn nothing_is_seen_through_a_window_that_fades() {
        let start = Instant::now();
        let mut stage = Stage::new();
        let mut look = |windows: &[Layer], ms| {
            let mut windows = windows.to_vec();
            let wait = stage.look(&mut windows, start + Duration::from_millis(ms));
            let scene = Scene::new(SCREEN, Part::Screen, &windows);
            (at(&scene, 50.0, 50.0), scene.wait.max(wait))
        };
        let (secret, page) = (hidden(1, MIDDLE), window(2, ALL));
        let menu = Layer {
            is_for_people: false,
            ..window(3, MIDDLE)
        };

        assert_eq!(look(&[secret], 0), (Part::Black, FADE));
        assert_eq!(look(&[secret], 300), (Part::Black, NOTHING));
        // It has just come up, so its own picture is taken.
        assert_eq!(look(&[secret, page], 1000), (Part::Window(2), NOTHING));
        assert_eq!(look(&[secret, page], 1300), (Part::Screen, NOTHING));
        assert_eq!(look(&[secret, page], 60_000), (Part::Screen, NOTHING));
        // Nobody can take one of a menu.
        assert_eq!(look(&[secret, menu], 61_000), (Part::Black, FADE));
        assert_eq!(look(&[secret, menu], 61_300), (Part::Screen, NOTHING));

        // One that must not be seen closes, or moves away.
        assert_eq!(look(&[page], 62_000), (Part::Black, FADE));
        assert_eq!(look(&[page], 62_300), (Part::Screen, NOTHING));
        // In the place of an overlay, there is another picture anyway. Once it
        // closes, a moment later nothing has to be put together any more.
        let overlay = glass(hidden(4, MIDDLE));
        assert_eq!(look(&[page, overlay], 63_000), (Part::Window(2), NOTHING));
        assert_eq!(look(&[page], 63_100), (Part::Window(2), FADE));
        assert_eq!(look(&[page], 63_400), (Part::Screen, NOTHING));

        // Windows that hide nothing are never waited for.
        assert_eq!(look(&[page], 70_000), (Part::Screen, NOTHING));
        assert_eq!(look(&[page, menu], 71_000), (Part::Screen, NOTHING));
    }
}
