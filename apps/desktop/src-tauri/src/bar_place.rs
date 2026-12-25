//! Where the bar is on its display. It stands near the top or near the bottom,
//! and goes to the other end when it covers something the user has to see.
//!
//! All lengths are in the same units, whichever those are.

use sky_platform::Rect;

/// Around what the user has to see, for its frame and a few words.
const ROOM: f64 = 24.0;
/// Of a display. Nothing this large can be cleared of the bar, and it does not
/// have to be.
const LARGE: f64 = 0.4;

/// The bar with everything it shows, and which end of it the pill is at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub area: Rect,
    /// The pill is at the bottom and what belongs to it above. Otherwise it is
    /// the other way round.
    pub is_low: bool,
}

/// How high the pill is by itself, and how far it stays away from the end of
/// the display.
#[derive(Debug, Clone, Copy)]
pub struct Pill {
    pub height: f64,
    pub margin: f64,
}

impl Bar {
    /// The same bar with more or less to show. The pill stays where it is, and
    /// everything else goes where there is room for it. It gets wider or
    /// narrower to both sides, and no wider than the display.
    #[must_use]
    pub fn with_size(self, width: f64, height: f64, pill: Pill, display: Rect) -> Self {
        let Rect { y, height: now, .. } = self.area;
        let width = width.min(display.width);
        let height = height.min(display.height - pill.margin).max(pill.height);
        // Whoever has dragged it half off the display wants it there.
        let x = if width == self.area.width {
            self.area.x
        } else {
            (self.area.center().x - width / 2.0)
                .min(display.x + display.width - width)
                .max(display.x)
        };
        let top = if self.is_low {
            y + now - pill.height
        } else {
            y
        };
        let is_low = top + pill.height / 2.0 > display.center().y;
        let y = if is_low {
            top + pill.height - height
        } else {
            top
        };
        Self {
            area: Rect::new(x, y, width, height),
            is_low,
        }
    }

    /// Where the bar has to go so that `seen` is free. `None` if it can stay:
    /// it covers nothing, or it would cover it there as well.
    #[must_use]
    pub fn clear_of(self, seen: Rect, pill: Pill, display: Rect) -> Option<Self> {
        let is_large = seen.width * seen.height > display.width * display.height * LARGE;
        let seen = Rect::new(
            seen.x - ROOM,
            seen.y - ROOM,
            seen.width + 2.0 * ROOM,
            seen.height + 2.0 * ROOM,
        );
        if is_large || !overlap(self.area, seen) {
            return None;
        }
        let is_low = !self.is_low;
        let y = if is_low {
            display.y + display.height - pill.margin - self.area.height
        } else {
            display.y + pill.margin
        };
        let there = Self {
            area: Rect { y, ..self.area },
            is_low,
        };
        (!overlap(there.area, seen)).then_some(there)
    }
}

/// Where the small button goes that clears the screen. The bottom of a display,
/// in the middle, is in the way of the least. If the bar is there, the button
/// goes to the top, and if something is marked in the middle, to one side.
#[must_use]
pub fn for_button(
    display: Rect,
    size: (f64, f64),
    margin: f64,
    at_top: bool,
    marked: &[Rect],
) -> Rect {
    let (width, height) = size;
    let room = display.width - width;
    let y = if at_top {
        display.y + margin
    } else {
        display.y + display.height - margin - height
    };
    let at = |x: f64| Rect::new(display.x + x, y, width, height);
    let places = [at(room / 2.0), at(room - margin), at(margin)];
    places
        .into_iter()
        .find(|place| !marked.iter().any(|marked| overlap(*place, *marked)))
        .unwrap_or(places[0])
}

fn overlap(one: Rect, other: Rect) -> bool {
    one.x < other.x + other.width
        && other.x < one.x + one.width
        && one.y < other.y + other.height
        && other.y < one.y + one.height
}

#[cfg(test)]
mod tests {
    use super::*;

    const PILL: Pill = Pill {
        height: 84.0,
        margin: 24.0,
    };
    const DISPLAY: Rect = Rect::new(0.0, 0.0, 1920.0, 1040.0);

    fn bar(y: f64, height: f64, is_low: bool) -> Bar {
        Bar {
            area: Rect::new(638.0, y, 644.0, height),
            is_low,
        }
    }

    #[test]
    fn the_pill_stays_where_it_is_when_the_bar_grows() {
        for (before, height, after) in [
            (bar(24.0, 84.0, false), 400.0, bar(24.0, 400.0, false)),
            (bar(24.0, 400.0, false), 84.0, bar(24.0, 84.0, false)),
            // At the bottom there is only room above.
            (bar(932.0, 84.0, true), 400.0, bar(616.0, 400.0, true)),
            (bar(616.0, 400.0, true), 84.0, bar(932.0, 84.0, true)),
            // The user has dragged it to the other end.
            (bar(900.0, 84.0, false), 300.0, bar(684.0, 300.0, true)),
            (bar(-216.0, 300.0, true), 84.0, bar(0.0, 84.0, false)),
        ] {
            assert_eq!(before.with_size(644.0, height, PILL, DISPLAY), after);
        }
    }

    #[test]
    fn the_bar_is_as_wide_as_its_page_needs() {
        // The page is larger than the window that was made for it, because the
        // user wants large text. The middle stays where it is.
        let narrow = Bar {
            area: Rect::new(800.0, 24.0, 320.0, 84.0),
            is_low: false,
        };
        let wide = narrow.with_size(644.0, 84.0, PILL, DISPLAY).area;
        assert_eq!((wide.x, wide.width), (638.0, 644.0));
        // It stays on the display, also on a small one.
        let small = Rect::new(0.0, 0.0, 600.0, 400.0);
        let whole = narrow.with_size(644.0, 900.0, PILL, small).area;
        assert_eq!(whole, Rect::new(0.0, 24.0, 600.0, 376.0));
        let corner = Bar {
            area: Rect::new(1700.0, 24.0, 200.0, 84.0),
            is_low: false,
        };
        assert_eq!(corner.with_size(644.0, 84.0, PILL, DISPLAY).area.x, 1276.0);
    }

    #[test]
    fn the_small_button_stands_on_nothing_that_is_marked() {
        let place = |at_top, marked: &[Rect]| {
            let at = for_button(DISPLAY, (168.0, 60.0), 12.0, at_top, marked);
            (at.x, at.y)
        };
        assert_eq!(place(false, &[]), (876.0, 968.0));
        assert_eq!(place(true, &[]), (876.0, 12.0));
        // The line to write in, at the bottom of a chat.
        let line = Rect::new(600.0, 965.0, 720.0, 44.0);
        assert_eq!(place(false, &[line]), (1740.0, 968.0));
        let corner = Rect::new(1800.0, 960.0, 100.0, 60.0);
        assert_eq!(place(false, &[line, corner]), (12.0, 968.0));
        // There is no better place.
        let all = Rect::new(0.0, 900.0, 1920.0, 140.0);
        assert_eq!(place(false, &[all]), (876.0, 968.0));
    }

    #[test]
    fn the_bar_goes_to_the_other_end_when_it_is_in_the_way() {
        let (top, bottom) = (bar(24.0, 84.0, false), bar(932.0, 84.0, true));
        let at = |x, y| Rect::new(x, y, 80.0, 20.0);
        for (name, before, seen, after) in [
            ("under the bar", top, at(900.0, 60.0), Some(bottom)),
            ("just below it", top, at(900.0, 120.0), Some(bottom)),
            ("well below it", top, at(900.0, 200.0), None),
            ("beside it", top, at(100.0, 60.0), None),
            (
                "under it at the bottom",
                bottom,
                at(900.0, 950.0),
                Some(top),
            ),
            ("on another display", top, at(2500.0, 60.0), None),
            // From one end to the other.
            (
                "in the way at both ends",
                top,
                Rect::new(900.0, 0.0, 80.0, 1040.0),
                None,
            ),
            // The document that someone writes in.
            (
                "most of the display",
                top,
                Rect::new(0.0, 60.0, 1920.0, 800.0),
                None,
            ),
        ] {
            assert_eq!(before.clear_of(seen, PILL, DISPLAY), after, "{name}");
        }
        // On a display to the left and above.
        let there = Rect::new(-1920.0, -1080.0, 1920.0, 1080.0);
        let moved = Bar {
            area: Rect::new(-1200.0, -1056.0, 644.0, 200.0),
            is_low: false,
        }
        .clear_of(at(-1000.0, -1000.0), PILL, there)
        .unwrap();
        assert_eq!(moved.area.y, -224.0);
        assert!(moved.is_low);
    }
}
