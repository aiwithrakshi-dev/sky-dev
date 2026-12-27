//! What the agent sees: pictures of the displays, and the controls of the
//! window in front.

use std::fmt::Write;

use sky_platform::{Element, Frame, FrameMap, Point, Result, WindowContents};

use crate::{action::Place, gate::Target};

/// A grid this size is compared to notice changes.
const GRID: (u32, u32) = (64, 36);
/// How much one cell has to change, out of 255. A blinking cursor stays below.
const NOTICEABLE: u8 = 16;

/// The picture of one display.
#[derive(Debug, Clone)]
pub struct Shot {
    /// Counted from 1, as models see it.
    pub number: u32,
    pub map: FrameMap,
    pub jpeg: Vec<u8>,
    brightness: Vec<u8>,
}

impl Shot {
    /// `longest_edge` and `quality` decide how much a model gets to see.
    pub fn new(number: u32, frame: &Frame, longest_edge: u32, quality: u8) -> Result<Self> {
        let small = frame.downscaled(longest_edge);
        Ok(Self {
            number,
            map: small.map(),
            jpeg: small.to_jpeg(quality)?,
            brightness: brightness(&small),
        })
    }

    fn differs_from(&self, other: &Self) -> bool {
        self.map != other.map
            || self
                .brightness
                .iter()
                .zip(&other.brightness)
                .any(|(new, old)| new.abs_diff(*old) > NOTICEABLE)
    }
}

/// The average brightness of each cell of the grid.
fn brightness(frame: &Frame) -> Vec<u8> {
    let (width, height) = frame.size();
    let mut cells = vec![(0_u64, 0_u64); (GRID.0 * GRID.1) as usize];
    for y in 0..height {
        for x in 0..width {
            let cell = (y * GRID.1 / height) * GRID.0 + x * GRID.0 / width;
            if let (Some([red, green, blue]), Some((sum, count))) =
                (frame.pixel(x, y), cells.get_mut(cell as usize))
            {
                *sum += u64::from(red) + u64::from(green) + u64::from(blue);
                *count += 3;
            }
        }
    }
    cells
        .into_iter()
        .map(|(sum, count)| (sum / count.max(1)) as u8)
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct Observation {
    pub shots: Vec<Shot>,
    /// `None` if there is no window, or it could not be read.
    pub window: Option<WindowContents>,
    /// The pictures show only this window, which may be covered by others.
    pub one_window: bool,
}

impl Observation {
    /// The pictures that look different from those of an earlier observation.
    pub(crate) fn changed_since<'a>(
        &'a self,
        earlier: Option<&'a Self>,
    ) -> impl Iterator<Item = &'a Shot> {
        self.shots.iter().filter(move |shot| {
            earlier
                .and_then(|earlier| earlier.shot(shot.number))
                .is_none_or(|old| shot.differs_from(old))
        })
    }

    fn shot(&self, number: u32) -> Option<&Shot> {
        self.shots.iter().find(|shot| shot.number == number)
    }

    pub(crate) fn element(&self, id: u32) -> Option<&Element> {
        self.elements().iter().find(|element| element.id == id)
    }

    fn elements(&self) -> &[Element] {
        self.window
            .as_ref()
            .map_or(&[], |window| window.elements.as_slice())
    }

    /// The smallest control at a position, which is the one a click hits.
    fn element_at(&self, position: Point) -> Option<&Element> {
        self.elements()
            .iter()
            .filter(|element| element.bounds.contains(position))
            .min_by(|a, b| {
                let area = |element: &Element| element.bounds.width * element.bounds.height;
                area(a).total_cmp(&area(b))
            })
    }

    /// Where a place is on the screen, and the control there. The error is
    /// written for the model.
    pub(crate) fn locate(
        &self,
        place: Place,
    ) -> std::result::Result<(Point, Option<&Element>), String> {
        match place {
            Place::Element(id) => {
                let element = self.element(id).ok_or_else(|| {
                    format!("there is no control {id} in the latest list. It may have disappeared")
                })?;
                if !element.enabled {
                    return Err(format!("control {id} is disabled"));
                }
                Ok((element.bounds.center(), Some(element)))
            }
            Place::Pixel { display, x, y } => {
                let shot = self
                    .shot(display)
                    .ok_or_else(|| format!("there is no display {display}"))?;
                let position = shot.map.to_screen(Point::new(x, y)).ok_or_else(|| {
                    format!(
                        "({x}, {y}) is outside the picture of display {display}, which is {} by {}",
                        shot.map.width, shot.map.height
                    )
                })?;
                Ok((position, self.element_at(position)))
            }
        }
    }

    pub(crate) fn target<'a>(&'a self, element: Option<&'a Element>) -> Target<'a> {
        let (app, window) = self
            .window
            .as_ref()
            .map_or(("", ""), |window| (&window.app, &window.title));
        Target {
            app,
            window,
            element,
            focused: self.elements().iter().find(|element| element.focused),
        }
    }

    /// The controls as text for the model, with positions in its pictures.
    pub(crate) fn list(&self) -> String {
        let Some(window) = &self.window else {
            return "No window could be read. Use the picture.".to_owned();
        };
        let kind = if self.one_window {
            "The window you work in"
        } else {
            "Window in front"
        };
        let mut text = format!(
            "{kind}: {:?} of the app {:?}. Its controls:\n",
            window.title, window.app
        );
        for element in &window.elements {
            let middle = element.bounds.center();
            let place = self
                .shots
                .iter()
                .find_map(|shot| Some((shot, shot.map.to_frame(middle)?)));
            // Not on any display, so nobody can click it. In the background
            // that does not matter.
            if place.is_none() && !self.one_window {
                continue;
            }
            // Writing to a string cannot fail.
            let _ = write!(
                text,
                "[{}] {} {:?}",
                element.id, element.role, element.label
            );
            if let Some((shot, pixel)) = place {
                let _ = write!(text, " at {},{}", pixel.x, pixel.y);
                if self.shots.len() > 1 {
                    let _ = write!(text, " on display {}", shot.number);
                }
            }
            if let Some(value) = &element.value {
                let _ = write!(text, ", contains {value:?}");
            }
            for (applies, note) in [
                (element.focused, ", has the keyboard"),
                (!element.enabled, ", disabled"),
                (element.secure, ", password field for the user only"),
            ] {
                if applies {
                    text.push_str(note);
                }
            }
            text.push('\n');
        }
        if window.elements.is_empty() {
            text.push_str("(none)\n");
        }
        if window.truncated {
            text.push_str("(more were left out)\n");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use sky_platform::{Display, Rect, WindowId};

    use super::*;

    fn frame(width: u32, height: u32, bounds: Rect, change: impl Fn(u32, u32) -> bool) -> Frame {
        let bytes: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| if change(x, y) { [0; 4] } else { [255; 4] })
            .collect();
        let display = Display {
            id: 1,
            name: "Display 1".into(),
            bounds,
            scale: 1.0,
            primary: true,
        };
        Frame::from_bgra(display, width, height, width as usize * 4, &bytes).unwrap()
    }

    fn shot(number: u32, bounds: Rect, change: impl Fn(u32, u32) -> bool) -> Shot {
        Shot::new(number, &frame(1280, 720, bounds, change), 1280, 80).unwrap()
    }

    fn element(id: u32, label: &str, bounds: Rect) -> Element {
        Element {
            id,
            role: "button",
            label: label.into(),
            value: None,
            bounds,
            enabled: true,
            focused: false,
            secure: false,
        }
    }

    const SCREEN: Rect = Rect::new(0.0, 0.0, 2560.0, 1440.0);

    fn observation() -> Observation {
        Observation {
            shots: vec![
                shot(1, SCREEN, |_, _| false),
                shot(2, Rect::new(2560.0, 0.0, 1280.0, 720.0), |_, _| false),
            ],
            window: Some(WindowContents {
                window: WindowId(1),
                app: "Mail".into(),
                title: "Inbox".into(),
                elements: vec![
                    element(1, "Window", SCREEN),
                    element(2, "Send", Rect::new(200.0, 100.0, 40.0, 20.0)),
                    Element {
                        enabled: false,
                        ..element(3, "Gone", Rect::new(2600.0, 10.0, 20.0, 20.0))
                    },
                ],
                truncated: true,
            }),
            one_window: false,
        }
    }

    #[test]
    fn only_real_changes_count() {
        let blank = shot(1, SCREEN, |_, _| false);
        // A text cursor, a word, and a small icon.
        let cursor = shot(1, SCREEN, |x, y| x == 400 && (300..318).contains(&y));
        let word = shot(1, SCREEN, |x, y| {
            (400..440).contains(&x) && (300..312).contains(&y) && x % 4 < 2
        });
        let icon = shot(1, SCREEN, |x, y| {
            (800..816).contains(&x) && (20..36).contains(&y)
        });
        assert!(!cursor.differs_from(&blank));
        assert!(word.differs_from(&blank));
        assert!(icon.differs_from(&blank));

        let before = observation();
        let mut after = observation();
        after.shots[1] = shot(2, Rect::new(2560.0, 0.0, 1280.0, 720.0), |x, _| x < 100);
        let changed: Vec<_> = after
            .changed_since(Some(&before))
            .map(|s| s.number)
            .collect();
        assert_eq!(changed, [2]);
        assert_eq!(after.changed_since(None).count(), 2);
    }

    #[test]
    fn places_are_found_and_mistakes_explained() {
        let observation = observation();
        let (position, found) = observation.locate(Place::Element(2)).unwrap();
        assert_eq!(position, Point::new(220.0, 110.0));
        assert_eq!(found.unwrap().label, "Send");

        // The picture is half the size of the display. The smallest control
        // at that position counts, not the window around it.
        let pixel = |display, x, y| Place::Pixel { display, x, y };
        let (_, found) = observation.locate(pixel(1, 110.0, 55.0)).unwrap();
        assert_eq!(found.unwrap().label, "Send");
        let (position, found) = observation.locate(pixel(2, 0.0, 0.0)).unwrap();
        assert_eq!(position, Point::new(2560.5, 0.5));
        assert!(found.is_none());

        for (place, reason) in [
            (Place::Element(9), "no control 9"),
            (Place::Element(3), "disabled"),
            (pixel(3, 0.0, 0.0), "no display 3"),
            (pixel(1, 1280.0, 0.0), "outside"),
        ] {
            let error = observation.locate(place).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn controls_are_listed_with_picture_positions() {
        let list = observation().list();
        assert!(list.contains("\"Inbox\" of the app \"Mail\""), "{list}");
        assert!(
            list.contains("[2] button \"Send\" at 110,55 on display 1"),
            "{list}"
        );
        assert!(
            list.contains("[3] button \"Gone\" at 50,20 on display 2, disabled"),
            "{list}"
        );
        assert!(list.contains("left out"), "{list}");

        // In the background, a control does not have to be visible.
        let hidden = Observation {
            shots: Vec::new(),
            one_window: true,
            ..observation()
        };
        assert!(hidden.list().contains("[2] button \"Send\"\n"));
    }
}
