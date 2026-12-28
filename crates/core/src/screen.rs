//! What the agent sees: pictures of the displays, and the controls of the
//! window in front.

use std::{cmp::Reverse, collections::HashSet, fmt::Write};

use sky_platform::{Element, Frame, FrameMap, OpenWindow, Point, Result, WindowContents};

use crate::{action::Place, gate::Target};

/// A grid this size is compared to notice changes.
const GRID: (u32, u32) = (64, 36);
/// How much one cell has to change, out of 255. A blinking cursor stays below.
const NOTICEABLE: u8 = 16;
/// What is called the same as a control is often only a part of it.
const PARTS: &[&str] = &["text", "image", "group", "window"];
/// So many cells have to change before a model gets another picture. A letter that was typed,
/// a clock or a tick is in the list of controls as well.
const WORTH_SHOWING: usize = 12;
/// About how much a model reads about the controls, on top of the pictures.
/// Sky-Dev itself knows all of them.
const LIST_TOKENS: usize = 1000;
/// The same for a single window that nobody sees. Places in its picture help little there.
const LIST_TOKENS_OF_ONE_WINDOW: usize = 2000;
/// Shorter words say nothing about which control is meant.
const SHORTEST_WORD: usize = 3;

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
        self.map != other.map || self.changed_cells(other) > 0
    }

    fn changed_cells(&self, other: &Self) -> usize {
        let cells = self.brightness.iter().zip(&other.brightness);
        cells
            .filter(|(new, old)| new.abs_diff(**old) > NOTICEABLE)
            .count()
    }

    /// Whether a model that has seen `last` needs this one as well. If nothing else tells
    /// it about a small change, the picture does.
    pub(crate) fn is_worth_showing(&self, last: &Self, is_told: bool) -> bool {
        let changed = self.changed_cells(last);
        self.map != last.map || changed >= WORTH_SHOWING || changed > 0 && !is_told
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
    /// Where the pointer was, in screen units. The pictures leave it out.
    pub pointer: Option<Point>,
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

    /// The window that was read, which is the one the user works in.
    pub(crate) fn in_front(&self) -> Option<OpenWindow> {
        self.window.as_ref().map(|window| OpenWindow {
            id: window.window,
            app: window.app.clone(),
            title: window.title.clone(),
        })
    }

    /// Whether anything looks different from an earlier observation, or a
    /// control says something else: a number that goes up by one can hardly be
    /// seen.
    pub(crate) fn differs_from(&self, earlier: &Self) -> bool {
        self.changed_since(Some(earlier)).next().is_some() || self.list() != earlier.list()
    }

    /// Whether something happened since an earlier look. Counts only on the
    /// display with this position, if it is on one.
    pub(crate) fn has_moved_on_from(&self, earlier: &Self, at: Option<Point>) -> bool {
        let window = |screen: &Self| screen.window.as_ref().map(|window| window.window);
        let shows = |shot: &Shot| at.is_some_and(|at| shot.map.bounds.contains(at));
        let anywhere = !self.shots.iter().any(shows);
        window(self) != window(earlier)
            || self
                .changed_since(Some(earlier))
                .any(|shot| anywhere || shows(shot))
    }

    fn shot(&self, number: u32) -> Option<&Shot> {
        self.shots.iter().find(|shot| shot.number == number)
    }

    pub(crate) fn element(&self, id: u32) -> Option<&Element> {
        self.elements().iter().find(|element| element.id == id)
    }

    /// The control that has taken the place of one that is gone: a page that
    /// loads anew builds all of them anew.
    pub(crate) fn same_as(&self, gone: &Element) -> Option<&Element> {
        self.elements().iter().find(|element| {
            element.role == gone.role
                && element.label == gone.label
                && element.bounds.contains(gone.bounds.center())
        })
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

    /// The one control with exactly these words on it. Of several, it is the
    /// one that was not there `before`. The error is written for the model.
    fn named(&self, name: &str, before: Option<&Self>) -> std::result::Result<&Element, String> {
        let mut found: Vec<_> = self
            .elements()
            .iter()
            .filter(|element| is_called(&element.label, name))
            .collect();
        let is_part = |element: &&Element| PARTS.contains(&element.role);
        if !found.iter().all(is_part) {
            found.retain(|element| !is_part(element));
        }
        let new: Vec<_> = found
            .iter()
            .copied()
            .filter(|element| before.is_some_and(|before| before.element(element.id).is_none()))
            .collect();
        let found = if new.len() == 1 { new } else { found };
        match found.as_slice() {
            [element] => Ok(element),
            [] => Err(format!("no control in the window is called {name:?}")),
            _ => Err(format!(
                "several controls are called {name:?}. Use element_id"
            )),
        }
    }

    /// Where a place is on the screen, and the control there. `before` is what
    /// the model saw when it planned the step, if others were taken since: what
    /// it calls by its name was brought up by them, such as an item of a menu.
    /// The error is written for the model.
    pub(crate) fn locate(
        &self,
        place: &Place,
        before: Option<&Self>,
    ) -> std::result::Result<(Point, Option<&Element>), String> {
        match place {
            Place::Element(id) => {
                let element = self.element(*id).ok_or_else(|| {
                    format!("there is no control {id} in the latest list. It may have disappeared")
                })?;
                Ok((element.bounds.center(), Some(element)))
            }
            Place::Named(name) => {
                let element = self.named(name, before)?;
                Ok((element.bounds.center(), Some(element)))
            }
            Place::Pointer => {
                let position = self
                    .pointer
                    .ok_or_else(|| "it is not known where the pointer is".to_owned())?;
                Ok((position, self.element_at(position)))
            }
            Place::Pixel { display, x, y } => {
                let shot = self
                    .shot(*display)
                    .ok_or_else(|| format!("there is no display {display}"))?;
                let position = shot.map.to_screen(Point::new(*x, *y)).ok_or_else(|| {
                    format!(
                        "({x}, {y}) is outside the picture of display {display}, which is {} by {}",
                        shot.map.width, shot.map.height
                    )
                })?;
                Ok((position, self.element_at(position)))
            }
        }
    }

    /// Where the user points, so that a model knows what "this" is. `there` is
    /// what a click would reach. `None` if no picture shows the place.
    pub(crate) fn pointed_at(&self, there: Option<&WindowContents>) -> Option<String> {
        let pointer = self.pointer?;
        let (shot, pixel) = self
            .shots
            .iter()
            .find_map(|shot| Some((shot, shot.map.to_frame(pointer)?)))?;
        let mut text = format!(
            "Their pointer is at {},{} on display {}",
            pixel.x, pixel.y, shot.number
        );
        if let Some((window, element)) =
            there.and_then(|window| Some((window, window.elements.first()?)))
        {
            // Writing to a string cannot fail.
            let _ = if self.element(element.id).is_some() {
                write!(text, ", on control {}", element.id)
            } else {
                write!(
                    text,
                    ", on the {} {:?} of the app {:?}, which is not in the list",
                    element.role, element.label, window.app
                )
            };
        }
        text.push('.');
        Some(text)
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
            unfolded: self
                .elements()
                .iter()
                .any(|element| element.role == "combo box" && element.on == Some(true)),
        }
    }

    /// Every control as text, with positions in the pictures.
    pub(crate) fn list(&self) -> String {
        self.write(|_| true)
    }

    /// The same for the model. In a crowded window it only gets what matters most: what has
    /// the keyboard, what their words are about, and what can be used.
    pub(crate) fn list_for(&self, wishes: &[String]) -> String {
        let most = if self.one_window {
            LIST_TOKENS_OF_ONE_WINDOW
        } else {
            LIST_TOKENS
        };
        let wanted: Vec<String> = wishes.iter().flat_map(|wish| words(wish)).collect();
        let mut ranked: Vec<_> = self
            .elements()
            .iter()
            .filter(|element| self.one_window || self.place_of(element).is_some())
            .collect();
        // Those that matter equally stay in the order of the window.
        ranked.sort_by_key(|element| Reverse(weight(element, &wanted)));
        let mut tokens = 0;
        let kept: HashSet<u32> = ranked
            .into_iter()
            .take_while(|element| {
                tokens += length(element);
                tokens <= most
            })
            .map(|element| element.id)
            .collect();
        self.write(|element| kept.contains(&element.id))
    }

    /// Where a control is in the pictures.
    fn place_of(&self, element: &Element) -> Option<(&Shot, Point)> {
        let middle = element.bounds.center();
        self.shots
            .iter()
            .find_map(|shot| Some((shot, shot.map.to_frame(middle)?)))
    }

    fn write(&self, is_kept: impl Fn(&Element) -> bool) -> String {
        let Some(window) = &self.window else {
            return if self.one_window {
                "The window you work in cannot be read. It may be busy, or closed. Wait a moment, or choose one with focus_window or open_app."
            } else {
                "No window could be read. Use the picture."
            }
            .to_owned();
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
        let mut left_out = 0;
        for element in &window.elements {
            let place = self.place_of(element);
            // Not on any display, so nobody can click it. In the background
            // that does not matter.
            if place.is_none() && !self.one_window {
                continue;
            }
            if !is_kept(element) {
                left_out += 1;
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
                (element.on == Some(true), ", on"),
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
        if left_out > 0 {
            // Writing to a string cannot fail.
            let _ = writeln!(text, "({left_out} more were left out)");
        }
        text
    }
}

/// Whether something can be done with a control. The error is written for the
/// model.
pub(crate) fn usable(element: &Element) -> std::result::Result<(), String> {
    if element.enabled {
        Ok(())
    } else {
        Err(format!("control {} is disabled", element.id))
    }
}

/// Whether a control has exactly these words on it. Capitals and punctuation
/// do not count: models write "Save As" where the menu says "Save As...".
fn is_called(label: &str, name: &str) -> bool {
    let wanted = words(name);
    if wanted.is_empty() {
        return label.trim() == name.trim();
    }
    words(label) == wanted || words(without_shortcut(label)) == wanted
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// About how many tokens a control takes in the list: four letters each, and its role, its
/// number and its place.
fn length(element: &Element) -> usize {
    let value = element.value.as_ref().map_or(0, String::len);
    16 + (element.label.len() + value) / 4
}

/// How much a control matters for a task. `wanted` are the words of the user.
fn weight(element: &Element, wanted: &[String]) -> u32 {
    if element.focused || element.secure {
        return 100;
    }
    let is_wanted = words(&element.label)
        .iter()
        .any(|word| word.chars().count() >= SHORTEST_WORD && wanted.contains(word));
    let role = match element.role {
        "text field" | "combo box" => 50,
        "image" | "group" | "window" | "document" | "status bar" => 5,
        "text" => 10,
        "list item" | "row" | "tree item" => 20,
        // Whatever else there is can be pressed.
        _ => 40,
    };
    let is_silent = element.label.trim().is_empty() && element.value.is_none();
    let weight = if is_wanted { role + 60 } else { role };
    if is_silent || !element.enabled {
        weight / 4
    } else {
        weight
    }
}

/// Windows writes the shortcut behind the name of a menu item.
fn without_shortcut(label: &str) -> &str {
    let is_shortcut = |keys: &str| {
        let combined = keys.contains('+') && keys.split('+').all(|key| !key.is_empty());
        let function_key = keys
            .strip_prefix('F')
            .is_some_and(|number| number.parse::<u8>().is_ok());
        combined || function_key || keys == "Del"
    };
    match label.rsplit_once(' ') {
        Some((name, keys)) if is_shortcut(keys) => name,
        _ => label,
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
            on: None,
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
                secrets: Vec::new(),
            }),
            one_window: false,
            pointer: None,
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
        let (position, found) = observation.locate(&Place::Element(2), None).unwrap();
        assert_eq!(position, Point::new(220.0, 110.0));
        assert_eq!(found.unwrap().label, "Send");

        // The picture is half the size of the display. The smallest control
        // at that position counts, not the window around it.
        let pixel = |display, x, y| Place::Pixel { display, x, y };
        let (_, found) = observation.locate(&pixel(1, 110.0, 55.0), None).unwrap();
        assert_eq!(found.unwrap().label, "Send");
        let (position, found) = observation.locate(&pixel(2, 0.0, 0.0), None).unwrap();
        assert_eq!(position, Point::new(2560.5, 0.5));
        assert!(found.is_none());

        for (place, reason) in [
            (Place::Element(9), "no control 9"),
            (Place::Named("Sending".into()), "called \"Sending\""),
            (pixel(3, 0.0, 0.0), "no display 3"),
            (pixel(1, 1280.0, 0.0), "outside"),
        ] {
            let error = observation.locate(&place, None).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn controls_are_found_by_the_exact_words_on_them() {
        for (label, name, called) in [
            ("Save As...", "Save As", true),
            ("Save As… Ctrl+Shift+S", "Save as...", true),
            ("Speichern unter... Strg+S", "Speichern unter", true),
            ("Rename F2", "Rename", true),
            ("Delete Del", "Delete", true),
            ("ಉಳಿಸಿ", "ಉಳಿಸಿ", true),
            ("+", "+", true),
            ("+", "-", false),
            // Close is not good enough: it may do something else.
            ("Remove all accounts", "Remove", false),
            ("Remove", "Remove all", false),
            ("Page 2", "Page", false),
            ("Mode A+B", "Mode A+B", true),
            ("C++", "C++", true),
        ] {
            assert_eq!(is_called(label, name), called, "{label} {name}");
        }

        let there = |found: &[(&'static str, &str)]| Observation {
            window: Some(WindowContents {
                elements: found
                    .iter()
                    .zip(1..)
                    .map(|(&(role, label), id)| Element {
                        role,
                        ..element(id, label, Rect::new(0.0, 0.0, 10.0, 10.0))
                    })
                    .collect(),
                ..observation().window.unwrap()
            }),
            ..Observation::default()
        };
        let named = Place::Named("Save".into());
        // The words on a button are often a control of their own.
        let screen = there(&[("text", "Save"), ("button", "Save"), ("group", "Save")]);
        assert_eq!(screen.locate(&named, None).unwrap().1.unwrap().id, 2);
        let screen = there(&[("text", "Save")]);
        assert_eq!(screen.locate(&named, None).unwrap().1.unwrap().id, 1);
        // Nobody knows which of the two is meant.
        let screen = there(&[("button", "Save"), ("menu item", "Save")]);
        let error = screen.locate(&named, None).unwrap_err();
        assert!(error.contains("several"), "{error}");
        // Unless a step has just brought up one of them.
        let before = there(&[("button", "Save")]);
        let found = screen.locate(&named, Some(&before)).unwrap();
        assert_eq!(found.1.unwrap().id, 2);
        let found = screen.locate(&named, Some(&screen));
        assert!(found.unwrap_err().contains("several"));
        assert_eq!(
            before.locate(&named, Some(&before)),
            before.locate(&named, None)
        );
    }

    #[test]
    fn a_model_reads_what_matters_and_sky_dev_knows_the_rest() {
        let at = Rect::new(9.0, 9.0, 9.0, 9.0);
        let texts = (1..=400).map(|id| Element {
            role: "text",
            ..element(id, "Some news", at)
        });
        let field = Element {
            role: "text field",
            focused: true,
            ..element(402, "Search", at)
        };
        let far = [
            element(401, "Change the language", at),
            field,
            element(403, "Print...", at),
        ];
        let screen = Observation {
            window: Some(WindowContents {
                elements: texts.chain(far).collect(),
                ..observation().window.unwrap()
            }),
            ..observation()
        };
        let list = screen.list_for(&["Set the language to Kannada".to_owned()]);
        // About four characters to a token.
        assert!(list.len() / 4 < LIST_TOKENS + 50, "{}", list.len());
        // What can be used comes before what can only be read, and in the order of the window.
        let place = |words: &str| {
            list.find(words)
                .unwrap_or_else(|| panic!("{words}: {list}"))
        };
        assert!(place("[1] text") < place("[401] ") && place("[401] ") < place("[402] "));
        assert!(place("[403] ") < place("more were left out"));
        assert!(!list.contains("[300] "), "{list}");
        // Sky-Dev itself still knows it, and sees when it changes.
        let hidden = screen.locate(&Place::Element(300), None).unwrap();
        assert_eq!(hidden.1.unwrap().label, "Some news");
        assert!(screen.list().contains("[300] ") && !screen.list().contains("left out"));
        // A window with little in it is told whole.
        let small = observation();
        assert_eq!(small.list_for(&[]), small.list());
    }

    #[test]
    fn a_small_change_needs_no_picture_if_the_list_tells_it() {
        let before = shot(1, SCREEN, |_, _| false);
        let word = shot(1, SCREEN, |x, y| {
            (400..440).contains(&x) && (300..312).contains(&y)
        });
        let window = shot(1, SCREEN, |x, y| {
            (400..800).contains(&x) && (300..500).contains(&y)
        });
        assert!(!before.is_worth_showing(&before, false));
        assert!(!word.is_worth_showing(&before, true));
        assert!(word.is_worth_showing(&before, false));
        assert!(window.is_worth_showing(&before, true));
    }

    #[test]
    fn a_model_learns_what_the_user_points_at() {
        let mut screen = observation();
        assert_eq!(screen.pointed_at(None), None);
        screen.pointer = Some(Point::new(215.0, 105.0));
        let there = |id, app: &str| WindowContents {
            app: app.into(),
            elements: vec![element(id, "Send", SCREEN)],
            ..observation().window.unwrap()
        };
        let at = "Their pointer is at 107,52 on display 1";
        for (found, expected) in [
            (None, format!("{at}.")),
            (Some(there(2, "Mail")), format!("{at}, on control 2.")),
            (
                Some(there(9, "explorer")),
                format!(
                    "{at}, on the button \"Send\" of the app \"explorer\", which is not in the list."
                ),
            ),
        ] {
            assert_eq!(screen.pointed_at(found.as_ref()), Some(expected));
        }
        // On a display that nobody took a picture of.
        screen.pointer = Some(Point::new(-5.0, 0.0));
        assert_eq!(screen.pointed_at(None), None);
    }

    #[test]
    fn only_what_happens_in_the_right_place_is_a_change() {
        let before = observation();
        let there = Some(Point::new(10.0, 10.0));
        let other_display = Some(Point::new(2600.0, 10.0));
        let mut after = observation();
        assert!(!after.has_moved_on_from(&before, there));
        after.shots[1] = shot(2, Rect::new(2560.0, 0.0, 1280.0, 720.0), |x, _| x < 100);
        assert!(!after.has_moved_on_from(&before, there));
        assert!(after.has_moved_on_from(&before, other_display));
        assert!(after.has_moved_on_from(&before, None));
        // Another window that looks the same.
        let mut after = observation();
        after.window.as_mut().unwrap().window = WindowId(2);
        assert!(after.has_moved_on_from(&before, there));
    }

    #[test]
    fn the_pointer_is_a_place_of_its_own() {
        let at = Point::new(215.0, 105.0);
        let look = |elements| Observation {
            pointer: Some(at),
            window: Some(WindowContents {
                elements,
                ..observation().window.unwrap()
            }),
            ..Observation::default()
        };
        let send = element(2, "Send", Rect::new(200.0, 100.0, 40.0, 20.0));
        let (position, found) = look(vec![send.clone()])
            .locate(&Place::Pointer, None)
            .map(|(position, found)| (position, found.map(|found| found.label.clone())))
            .unwrap();
        assert_eq!((position, found.as_deref()), (at, Some("Send")));

        // Nothing there has a name: the gate has to know that.
        assert_eq!(
            look(Vec::new()).locate(&Place::Pointer, None),
            Ok((at, None))
        );
        let off = Element {
            enabled: false,
            ..send
        };
        assert!(usable(&off).unwrap_err().contains("disabled"));
        assert!(observation().locate(&Place::Pointer, None).is_err());
    }

    #[test]
    fn a_control_that_was_built_anew_is_found_again() {
        let save = |id, x| element(id, "Save", Rect::new(x, 100.0, 40.0, 20.0));
        let screen = |elements| Observation {
            window: Some(WindowContents {
                elements,
                ..observation().window.unwrap()
            }),
            ..Observation::default()
        };
        let gone = save(5, 200.0);
        let now = screen(vec![save(8, 400.0), save(9, 202.0)]);
        assert_eq!(now.same_as(&gone).map(|now| now.id), Some(9));
        assert_eq!(screen(vec![save(8, 400.0)]).same_as(&gone), None);
        // The same place, but something else.
        let other = element(9, "Delete", Rect::new(200.0, 100.0, 40.0, 20.0));
        assert_eq!(screen(vec![other]).same_as(&gone), None);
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
        assert!(!list.contains("left out"), "{list}");

        // In the background, a control does not have to be visible.
        let hidden = Observation {
            shots: Vec::new(),
            one_window: true,
            ..observation()
        };
        assert!(hidden.list().contains("[2] button \"Send\"\n"));
    }
}
