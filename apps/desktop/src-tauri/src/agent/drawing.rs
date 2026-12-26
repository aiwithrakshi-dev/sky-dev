//! What is drawn on the screen, in the screen's own units, and what of it each
//! display shows.

use serde::Serialize;
use sky_core::{Deed, Shape, StepReport};
use sky_platform::{Element, Point, Rect};

use crate::preferences::ModeName;

/// Around a spot that has no control, in the units of a page.
const SPOT: f64 = 44.0;
/// After so many looks without its control, about a second, a step is told
/// without a place. A click or a turn of the wheel is over sooner.
const LOOKS_WITHOUT: u32 = 6;

/// Everything on one display, in the units of its page. Mirrored in ipc.ts.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    /// Sky-Dev's own pointer.
    pointer: Option<Point>,
    marks: Vec<Drawn>,
    /// What is said about no place in particular.
    caption: Option<Note>,
    /// The caption would be in the way at the bottom.
    caption_on_top: bool,
    /// It belongs beside this instead: a window that lies over everything that
    /// is drawn, such as the Start menu.
    beside: Option<Rect>,
    /// What nothing should be written over, such as the bar.
    avoid: Vec<Rect>,
}

impl Drawing {
    /// Whether there is anything to see.
    pub fn shows_something(&self) -> bool {
        !self.marks.is_empty() || self.caption.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drawn {
    /// The same for as long as the mark is there.
    id: u32,
    shape: Shape,
    /// What it is about.
    area: Rect,
    /// Where something is dragged from.
    from: Option<Point>,
    note: Option<Note>,
}

/// The words at a mark.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Note {
    /// Of a step.
    number: Option<u32>,
    /// What there is to do, for a picture beside the words.
    deed: Option<Deed>,
    /// What a model says about it, in the user's language.
    text: Option<String>,
    /// What to do, exactly. Sky-Dev writes this itself.
    exact: Option<String>,
    caution: Option<String>,
}

/// One display, as its page counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page {
    /// In screen units.
    area: Rect,
    /// How many units of the page one unit of the screen is.
    units: f64,
}

impl Page {
    /// `corner` and `size` are in pixels, and `scale` is 1.5 for 150 percent.
    /// `in_points` says that the screen counts in points, as a Mac does. A
    /// page always counts in points.
    pub fn new(corner: (i32, i32), size: (u32, u32), scale: f64, in_points: bool) -> Self {
        // Pixels to a unit of the screen.
        let unit = if in_points { scale } else { 1.0 };
        Self {
            area: Rect::new(
                f64::from(corner.0) / unit,
                f64::from(corner.1) / unit,
                f64::from(size.0) / unit,
                f64::from(size.1) / unit,
            ),
            units: unit / scale,
        }
    }

    pub fn shows(&self, point: Point) -> bool {
        self.area.contains(point)
    }

    fn point(&self, point: Point) -> Point {
        Point::new(
            (point.x - self.area.x) * self.units,
            (point.y - self.area.y) * self.units,
        )
    }

    fn rect(&self, rect: Rect) -> Rect {
        let corner = self.point(Point::new(rect.x, rect.y));
        Rect::new(
            corner.x,
            corner.y,
            rect.width * self.units,
            rect.height * self.units,
        )
    }

    fn around(&self, point: Point) -> Rect {
        let Point { x, y } = self.point(point);
        Rect::new(x - SPOT / 2.0, y - SPOT / 2.0, SPOT, SPOT)
    }
}

#[derive(Debug)]
struct Mark {
    id: u32,
    /// `None` for something that is only explained.
    step: Option<u32>,
    shape: Shape,
    /// `None` for a caption.
    place: Option<Place>,
    note: Option<Note>,
}

#[derive(Debug)]
struct Place {
    at: Point,
    /// Where something is dragged from.
    from: Option<Point>,
    /// As it was last seen.
    control: Option<Element>,
    /// It was scrolled away, or something lies over it.
    hidden: bool,
    /// At how many looks in a row.
    hidden_for: u32,
}

impl Mark {
    /// Whether its words are said without a place: it has none, or the user
    /// cannot see the place of the step that they are to do.
    fn is_said(&self) -> bool {
        self.place.as_ref().is_none_or(|place| {
            self.step.is_some() && place.hidden && place.hidden_for >= LOOKS_WITHOUT
        })
    }
}

/// What else is on the screen, in screen units.
#[derive(Debug, Clone, Copy, Default)]
pub struct Besides {
    pub bar: Option<Rect>,
    /// The button that clears the screen.
    pub button: Option<Rect>,
    /// A window that lies over everything that is drawn, and where in it there is
    /// something, if that is known.
    pub on_top: Option<Option<Rect>>,
}

/// Everything that Sky-Dev has drawn.
#[derive(Debug, Default)]
pub struct Drawings {
    marks: Vec<Mark>,
    pointer: Option<Point>,
    /// The highest number that a mark was given.
    last: u32,
    /// The user has wiped the screen, but the step goes on.
    wiped: bool,
}

impl Drawings {
    /// Explanations add up, and stay beside the step that comes with them. The
    /// next step takes the place of everything before it. Returns whether this
    /// one was there already.
    pub fn add(&mut self, report: &StepReport, mode: ModeName) -> bool {
        self.wiped = false;
        let explains = report.annotation.is_some();
        let step = (!explains).then_some(report.number);
        // Shown a second time, with a warning: it stays where it is.
        let known = self
            .marks
            .iter()
            .find(|mark| step.is_some() && mark.step == step)
            .map(|mark| mark.id);
        let is_next = |mark: &Mark| mark.step.is_some() && mark.step != step;
        if !explains && self.marks.iter().any(is_next) {
            self.marks.clear();
        } else {
            self.marks.retain(|mark| mark.step.is_none());
        }
        let guides = mode == ModeName::Guide;
        // In a guide the user has a pointer of their own.
        self.pointer = report.at.filter(|_| !explains && !guides);
        let id = known.unwrap_or_else(|| self.next());
        self.marks.push(Mark {
            id,
            step,
            shape: shape(report),
            place: report.at.map(|at| Place {
                at,
                from: report.from,
                control: report.element.clone(),
                hidden: false,
                hidden_for: 0,
            }),
            note: note(report, mode),
        });
        known.is_some()
    }

    /// Something said about no place in particular, as long as it stays.
    pub fn say(&mut self, text: &str) {
        self.marks.retain(|mark| mark.place.is_some());
        let id = self.next();
        self.marks.push(Mark {
            id,
            step: None,
            shape: Shape::Note,
            place: None,
            note: Some(Note {
                text: Some(text.to_owned()),
                ..Note::default()
            }),
        });
    }

    fn next(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    pub fn clear(&mut self) {
        self.marks.clear();
        self.pointer = None;
    }

    /// The step is over, and what was explained stays.
    pub fn end_step(&mut self) {
        self.marks.retain(|mark| mark.step.is_none());
        self.pointer = None;
    }

    /// Takes everything off the screen, but goes on following it.
    pub fn wipe(&mut self) {
        self.wiped = true;
    }

    /// Draws everything anew, so that it catches the eye again.
    pub fn again(&mut self) {
        self.wiped = false;
        for index in 0..self.marks.len() {
            let id = self.next();
            if let Some(mark) = self.marks.get_mut(index) {
                mark.id = id;
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    /// Whether the user can see anything of it that they might want to be rid
    /// of. A step that Sky-Dev takes itself is gone in a moment.
    pub fn can_be_cleared(&self, mode: ModeName) -> bool {
        !self.wiped
            && self
                .marks
                .iter()
                .any(|mark| mode == ModeName::Guide || mark.step.is_none())
    }

    /// The controls that are marked, as they were last seen.
    pub fn known(&self) -> Vec<Element> {
        self.marks
            .iter()
            .filter_map(|mark| mark.place.as_ref()?.control.clone())
            .collect()
    }

    /// Their numbers.
    pub fn controls(&self) -> Vec<u32> {
        self.known().iter().map(|control| control.id).collect()
    }

    /// Moves the marks to where their controls are now. Those that are missing
    /// are gone. One without a size is there and cannot be seen. `is_away` says
    /// that the user is in another app, where nothing is to be said about it.
    pub fn follow(&mut self, controls: &[Element], is_away: bool) {
        self.marks.retain_mut(|mark| {
            let Some(place) = &mut mark.place else {
                return true;
            };
            let now = place.control.as_ref().map(|known| {
                let mut controls = controls.iter();
                controls.find(|control| control.id == known.id)
            });
            if let Some(now) = now {
                place.hidden = now.is_none_or(|now| !now.bounds.has_size());
            }
            place.hidden_for = if place.hidden && !is_away {
                place.hidden_for.saturating_add(1)
            } else {
                0
            };
            let (Some(known), Some(now)) = (&mut place.control, now) else {
                return true;
            };
            if let Some(now) = now.filter(|_| !place.hidden) {
                place.at = now.bounds.center();
                *known = now.clone();
            }
            // The step waits on, in case its control was only built anew.
            now.is_some() || mark.step.is_some()
        });
    }

    /// The page may have moved. A control tells where it is now, and a spot in a
    /// picture does not. Returns whether there is one.
    pub fn scrolled(&mut self) -> bool {
        let is_a_spot = |place: &Place| place.control.is_none() && !place.hidden;
        let mut places = self.marks.iter().filter_map(|mark| mark.place.as_ref());
        if !places.any(|place| is_a_spot(place) || place.from.is_some()) {
            return false;
        }
        // The step goes on, and says what to do without a place.
        self.marks.retain_mut(|mark| {
            let Some(place) = &mut mark.place else {
                return true;
            };
            place.from = None;
            place.hidden |= place.control.is_none();
            place.control.is_some() || mark.step.is_some()
        });
        true
    }

    /// Everything that the user has to see, also after they have cleared the
    /// marks: the step goes on. What they are to use comes last.
    pub fn areas(&self) -> Vec<Rect> {
        let spot = |at: Point| Rect::new(at.x, at.y, 1.0, 1.0);
        let places = self.marks.iter().filter_map(|mark| mark.place.as_ref());
        places
            .filter(|place| !place.hidden)
            .flat_map(|place| {
                let bounds = place.control.as_ref().map(|control| control.bounds);
                // Something is taken hold of there first.
                let from = place.from.map(spot);
                from.into_iter()
                    .chain([bounds.unwrap_or_else(|| spot(place.at))])
            })
            .collect()
    }

    /// What is said about no place in particular, or `all` that is said. An
    /// explanation without a place comes before the step.
    fn caption(&self, all: bool) -> Option<Note> {
        let mut notes = self
            .marks
            .iter()
            .filter(|mark| all || mark.is_said())
            .filter_map(|mark| mark.note.clone());
        let mut caption = notes.next()?;
        for note in notes {
            let texts = [caption.text, note.text];
            let text = texts.into_iter().flatten().collect::<Vec<_>>().join("\n");
            caption = Note {
                text: (!text.is_empty()).then_some(text),
                caution: note.caution.or(caption.caution),
                ..note
            };
        }
        Some(caption)
    }

    /// What one display shows. `says_captions` is true for the one display that
    /// shows what has no place.
    pub fn on(&self, page: &Page, besides: &Besides, says_captions: bool) -> Drawing {
        let here = |area: &Rect| page.shows(area.center());
        let (bar, button) = (besides.bar.filter(here), besides.button.filter(here));
        if self.wiped {
            return Drawing::default();
        }
        // Nobody would see a frame below the Start menu. The words go beside it.
        let is_below = besides.on_top.is_some();
        let marks = self
            .marks
            .iter()
            .filter(|_| !is_below)
            .filter_map(|mark| {
                let place = mark.place.as_ref().filter(|place| !place.hidden)?;
                let area = place.control.as_ref().map(|control| control.bounds);
                page.shows(place.at).then(|| Drawn {
                    id: mark.id,
                    shape: mark.shape,
                    area: area.map_or_else(|| page.around(place.at), |area| page.rect(area)),
                    from: place.from.map(|from| page.point(from)),
                    note: mark.note.clone(),
                })
            })
            .collect();
        let caption = self.caption(is_below).filter(|_| says_captions);
        // Apps are opened at the bottom: from the Dock or the Start menu.
        let opens = caption
            .as_ref()
            .is_some_and(|note| note.deed == Some(Deed::Open));
        let bar_is_low = bar.is_some_and(|bar| bar.center().y > page.area.center().y);
        Drawing {
            pointer: self
                .pointer
                .filter(|pointer| !is_below && page.shows(*pointer))
                .map(|pointer| page.point(pointer)),
            marks,
            caption_on_top: caption.is_some() && (opens || bar_is_low),
            beside: besides
                .on_top
                .flatten()
                .filter(|area| caption.is_some() && here(area))
                .map(|area| page.rect(area)),
            caption,
            avoid: bar
                .into_iter()
                .chain(button)
                .map(|area| page.rect(area))
                .collect(),
        }
    }
}

fn shape(report: &StepReport) -> Shape {
    match &report.annotation {
        Some(annotation) => annotation.shape,
        None if report.from.is_some() => Shape::Arrow,
        None if report.element.is_some() => Shape::Highlight,
        None => Shape::Circle,
    }
}

fn note(report: &StepReport, mode: ModeName) -> Option<Note> {
    if let Some(annotation) = &report.annotation {
        let (text, caution) = (annotation.text.clone(), caution(report));
        return (text.is_some() || caution.is_some()).then(|| Note {
            text,
            caution,
            ..Note::default()
        });
    }
    let exact = Some(report.description.clone());
    match mode {
        ModeName::Guide => Some(Note {
            number: Some(report.number),
            deed: report.deed,
            text: Some(report.purpose.clone()).filter(|text| !text.trim().is_empty()),
            exact,
            caution: caution(report),
        }),
        // A whole letter would lie over the app while Sky-Dev types it. The bar
        // says what is being done.
        ModeName::Control | ModeName::Background if report.at.is_none() => None,
        ModeName::Control | ModeName::Background | ModeName::Preview => Some(Note {
            exact,
            ..Note::default()
        }),
    }
}

/// What a guide tells the user to be careful about, in Sky-Dev's own words.
pub fn caution(report: &StepReport) -> Option<String> {
    if report.for_the_user {
        return Some(
            "Passwords and codes are yours alone. Type it in the app, never in the Sky-Dev bar. Sky-Dev does not look at it there."
                .to_owned(),
        );
    }
    report.would_ask.map(|reason| format!("Careful: {reason}."))
}

#[cfg(test)]
mod tests {
    use sky_core::Annotation;

    use super::*;

    const BAR: Rect = Rect::new(600.0, 24.0, 644.0, 84.0);
    const ALONE: Besides = Besides {
        bar: None,
        button: None,
        on_top: None,
    };

    fn with_bar(bar: Rect) -> Besides {
        Besides {
            bar: Some(bar),
            ..ALONE
        }
    }

    fn button(id: u32, x: f64) -> Element {
        Element {
            id,
            role: "button",
            label: "Save".into(),
            value: None,
            bounds: Rect::new(x, 100.0, 80.0, 20.0),
            enabled: true,
            focused: false,
            on: None,
            secure: false,
        }
    }

    fn step(number: u32, control: Option<Element>) -> StepReport {
        StepReport {
            number,
            description: format!("Click {number}"),
            purpose: "Saves it".into(),
            at: control.as_ref().map(|control| control.bounds.center()),
            element: control,
            from: None,
            deed: Some(Deed::Click),
            annotation: None,
            would_ask: None,
            for_the_user: false,
        }
    }

    fn explains(control: Option<Element>, text: &str) -> StepReport {
        StepReport {
            deed: None,
            annotation: Some(Annotation {
                shape: Shape::Circle,
                text: Some(text.into()),
            }),
            ..step(9, control)
        }
    }

    /// A display as large as most, at 100 percent.
    fn page() -> Page {
        Page::new((0, 0), (1920, 1080), 1.0, false)
    }

    fn ids(drawings: &Drawings) -> Vec<u32> {
        let drawing = drawings.on(&page(), &ALONE, true);
        drawing.marks.iter().map(|mark| mark.id).collect()
    }

    #[test]
    fn a_page_counts_in_points_at_every_scaling() {
        // 40 units right and 30 down of the corner, 80 wide and 20 high, all
        // as the user sees them.
        let expected = Rect::new(40.0, 30.0, 80.0, 20.0);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for corner in [(0, 0), (-2560, 0), (0, -1440), (3000, 200)] {
                let size = (1920, 1080);
                // Windows counts in pixels.
                let page = Page::new(corner, size, scale, false);
                let (x, y) = (f64::from(corner.0), f64::from(corner.1));
                let there = Rect::new(
                    x + 40.0 * scale,
                    y + 30.0 * scale,
                    80.0 * scale,
                    20.0 * scale,
                );
                assert_eq!(page.rect(there), expected, "{scale} {corner:?}");
                assert!(page.shows(there.center()));
                // A Mac counts in points already.
                let page = Page::new(corner, size, scale, true);
                let there = Rect::new(x / scale + 40.0, y / scale + 30.0, 80.0, 20.0);
                assert_eq!(page.rect(there), expected, "{scale} {corner:?}");
            }
        }
        // The next display begins where this one ends.
        assert!(!page().shows(Point::new(1920.0, 0.0)));
    }

    #[test]
    fn explanations_add_up_and_the_next_step_replaces_everything() {
        let mut drawings = Drawings::default();
        drawings.add(&explains(Some(button(1, 0.0)), "one"), ModeName::Guide);
        drawings.add(&explains(Some(button(2, 200.0)), "two"), ModeName::Guide);
        assert_eq!(ids(&drawings), [1, 2]);
        assert_eq!(drawings.controls(), [1, 2]);
        // They stay beside the step that they were given with.
        assert!(!drawings.add(&step(1, Some(button(3, 400.0))), ModeName::Guide));
        assert_eq!(ids(&drawings), [1, 2, 3]);
        assert_eq!(drawings.areas().last().unwrap().x, 400.0);
        // The same step with a warning is the same mark.
        let warns = StepReport {
            would_ask: Some("this may send something"),
            ..step(1, Some(button(3, 400.0)))
        };
        assert!(drawings.add(&warns, ModeName::Guide));
        assert_eq!(ids(&drawings), [1, 2, 3]);
        let drawing = drawings.on(&page(), &ALONE, true);
        assert_eq!(
            drawing.marks[2].note,
            Some(Note {
                number: Some(1),
                deed: Some(Deed::Click),
                text: Some("Saves it".into()),
                exact: Some("Click 1".into()),
                caution: Some("Careful: this may send something.".into()),
            })
        );
        for mode in [ModeName::Guide, ModeName::Control] {
            drawings.add(&step(2, Some(button(4, 600.0))), mode);
            assert_eq!(drawings.marks.len(), 1);
            drawings.add(&step(1, Some(button(3, 400.0))), mode);
        }
        // What is explained next is about something new.
        drawings.add(&explains(None, "three"), ModeName::Guide);
        let drawing = drawings.on(&page(), &ALONE, true);
        assert!(drawing.marks.is_empty());
        assert_eq!(drawing.caption.unwrap().text.unwrap(), "three");
    }

    #[test]
    fn what_has_no_place_is_said_together() {
        let mut drawings = Drawings::default();
        for text in ["A firewall keeps others out.", "Yours is on."] {
            drawings.add(&explains(None, text), ModeName::Guide);
        }
        drawings.add(&step(1, None), ModeName::Guide);
        let caption = drawings.on(&page(), &ALONE, true).caption.unwrap();
        assert_eq!(
            caption.text.unwrap(),
            "A firewall keeps others out.\nYours is on.\nSaves it"
        );
        assert_eq!(caption.number, Some(1));
        assert_eq!(caption.exact.unwrap(), "Click 1");
    }

    #[test]
    fn an_explanation_may_come_with_a_warning() {
        let mut drawings = Drawings::default();
        let mut switch = explains(Some(button(1, 0.0)), "This turns it off");
        switch.would_ask = Some("this may switch it off");
        drawings.add(&switch, ModeName::Guide);
        // Also without a word from the model.
        switch.annotation = Some(Annotation {
            shape: Shape::Circle,
            text: None,
        });
        drawings.add(&switch, ModeName::Guide);
        let drawing = drawings.on(&page(), &ALONE, true);
        for mark in drawing.marks {
            let caution = mark.note.unwrap().caution.unwrap();
            assert_eq!(caution, "Careful: this may switch it off.");
        }
    }

    #[test]
    fn only_steps_of_sky_dev_itself_have_a_pointer() {
        let mut drawings = Drawings::default();
        for (mode, pointer) in [
            (ModeName::Control, true),
            (ModeName::Preview, true),
            (ModeName::Guide, false),
        ] {
            drawings.add(&step(1, Some(button(1, 0.0))), mode);
            let drawing = drawings.on(&page(), &ALONE, true);
            assert_eq!(drawing.pointer.is_some(), pointer, "{mode:?}");
        }
    }

    #[test]
    fn marks_follow_their_controls() {
        let mut drawings = Drawings::default();
        drawings.add(&explains(Some(button(1, 0.0)), "one"), ModeName::Guide);
        drawings.add(&explains(Some(button(2, 200.0)), "two"), ModeName::Guide);
        let scrolled_away = Element {
            bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
            ..button(1, 0.0)
        };
        drawings.follow(&[scrolled_away, button(2, 300.0)], false);
        let drawing = drawings.on(&page(), &ALONE, true);
        assert_eq!(drawing.marks.len(), 1);
        assert_eq!(drawing.marks[0].area.x, 300.0);
        // Back again.
        drawings.follow(&[button(1, 50.0), button(2, 300.0)], false);
        assert_eq!(ids(&drawings), [1, 2]);
        // Gone for good: there is nothing left to explain.
        drawings.follow(&[button(2, 300.0)], false);
        drawings.follow(&[button(1, 50.0), button(2, 300.0)], false);
        assert_eq!(ids(&drawings), [2]);
        // A step waits for its control to come back.
        drawings.add(&step(1, Some(button(3, 0.0))), ModeName::Guide);
        drawings.follow(&[], false);
        assert!(ids(&drawings).is_empty());
        drawings.follow(&[button(3, 0.0)], false);
        assert_eq!(ids(&drawings), [3]);
    }

    #[test]
    fn a_step_out_of_sight_is_still_told() {
        let mut drawings = Drawings::default();
        drawings.add(&explains(Some(button(1, 0.0)), "why"), ModeName::Guide);
        drawings.add(&step(1, Some(button(2, 200.0))), ModeName::Guide);
        let covered = |id| Element {
            bounds: Rect::new(200.0, 100.0, 0.0, 0.0),
            ..button(id, 200.0)
        };
        let both = [covered(1), covered(2)];
        let caption = |drawings: &Drawings| {
            let drawing = drawings.on(&page(), &ALONE, true);
            assert!(drawing.marks.is_empty());
            drawing.caption
        };
        // Not while they only click it, or turn the wheel.
        for _ in 1..LOOKS_WITHOUT {
            drawings.follow(&both, false);
        }
        assert_eq!(caption(&drawings), None);
        drawings.follow(&both, false);
        let told = caption(&drawings).unwrap();
        assert_eq!(told.number, Some(1));
        // What was explained about something out of sight is not.
        assert_eq!(told.text.as_deref(), Some("Saves it"));
        // Nor is anything written over another app.
        drawings.follow(&both, true);
        assert_eq!(caption(&drawings), None);
        drawings.follow(&both, false);
        assert_eq!(caption(&drawings), None);
        // It has its place again.
        for _ in 0..LOOKS_WITHOUT {
            drawings.follow(&[], false);
        }
        assert!(drawings.on(&page(), &ALONE, true).caption.is_some());
        drawings.follow(&[button(2, 200.0)], false);
        let drawing = drawings.on(&page(), &ALONE, true);
        assert_eq!((drawing.marks.len(), drawing.caption), (1, None));
    }

    #[test]
    fn what_sky_dev_types_does_not_lie_over_the_app() {
        let letter = StepReport {
            description: "Type “Dear Ana, ...”".into(),
            deed: Some(Deed::Type),
            ..step(1, None)
        };
        let mut drawings = Drawings::default();
        for (mode, is_told) in [
            (ModeName::Control, false),
            (ModeName::Background, false),
            // Nothing else happens there, and the user has to type it here.
            (ModeName::Preview, true),
            (ModeName::Guide, true),
        ] {
            drawings.clear();
            drawings.add(&letter, mode);
            let drawing = drawings.on(&page(), &ALONE, true);
            assert_eq!(drawing.caption.is_some(), is_told, "{mode:?}");
            // At its place it says what is done there.
            drawings.add(&step(2, Some(button(1, 0.0))), mode);
            let drawing = drawings.on(&page(), &ALONE, true);
            assert!(drawing.marks[0].note.is_some(), "{mode:?}");
        }
    }

    #[test]
    fn wiping_hides_without_forgetting() {
        let mut drawings = Drawings::default();
        drawings.add(&step(1, Some(button(1, 0.0))), ModeName::Guide);
        assert!(drawings.can_be_cleared(ModeName::Guide));
        assert_eq!(drawings.areas().len(), 1);
        drawings.wipe();
        // The step goes on, so nothing of ours may lie over its control.
        assert_eq!(drawings.areas().len(), 1);
        let nothing = drawings.on(&page(), &with_bar(BAR), true);
        assert_eq!(nothing, Drawing::default());
        assert!(!drawings.can_be_cleared(ModeName::Guide));
        assert_eq!(drawings.controls(), [1]);
        // Drawn anew, it closes in on the control again.
        drawings.again();
        assert_eq!(ids(&drawings), [2]);
        drawings.wipe();
        drawings.add(&step(2, Some(button(1, 0.0))), ModeName::Guide);
        assert_eq!(ids(&drawings), [3]);

        // What Sky-Dev does itself is over before anyone could clear it.
        drawings.add(&step(3, Some(button(1, 0.0))), ModeName::Control);
        assert!(!drawings.can_be_cleared(ModeName::Control));
        drawings.add(&explains(None, "why"), ModeName::Control);
        assert!(drawings.can_be_cleared(ModeName::Control));
        drawings.end_step();
        assert!(!drawings.is_empty());
        drawings.clear();
        assert!(drawings.is_empty());
        // Nothing is drawn, so there is nothing to clear.
        assert!(!drawings.can_be_cleared(ModeName::Guide));
    }

    #[test]
    fn each_display_shows_what_is_on_it() {
        let mut drawings = Drawings::default();
        drawings.add(&explains(Some(button(1, 100.0)), "here"), ModeName::Guide);
        drawings.add(&explains(Some(button(2, 2020.0)), "there"), ModeName::Guide);
        drawings.add(&explains(None, "both"), ModeName::Guide);
        let (first, second) = (page(), Page::new((1920, 0), (1920, 1080), 1.0, false));
        let clears = Rect::new(2796.0, 1000.0, 168.0, 60.0);
        let besides = Besides {
            button: Some(clears),
            ..with_bar(BAR)
        };
        let one = drawings.on(&first, &besides, true);
        let two = drawings.on(&second, &besides, false);
        assert_eq!((one.marks.len(), two.marks.len()), (1, 1));
        assert_eq!(two.marks[0].area.x, 100.0);
        // Words without a place are said once, and the bar is on one display.
        assert_eq!(
            (one.caption.is_some(), two.caption.is_some()),
            (true, false)
        );
        // The bar is on the first, and the button is on the second.
        assert_eq!((one.avoid[0].x, two.avoid[0].x), (600.0, 876.0));
        assert_eq!((one.avoid.len(), two.avoid.len()), (1, 1));
    }

    #[test]
    fn the_caption_keeps_out_of_the_way() {
        let mut drawings = Drawings::default();
        let low = Rect::new(600.0, 960.0, 644.0, 84.0);
        let opens = StepReport {
            deed: Some(Deed::Open),
            ..step(1, None)
        };
        for (report, bar, on_top) in [
            (step(1, None), BAR, false),
            (step(1, None), low, true),
            // The Start menu opens at the bottom.
            (opens, BAR, true),
        ] {
            drawings.clear();
            drawings.add(&report, ModeName::Guide);
            let drawing = drawings.on(&page(), &with_bar(bar), true);
            assert!(drawing.caption.is_some());
            assert_eq!(drawing.caption_on_top, on_top);
        }
        // An answer takes the place of what was said before.
        drawings.clear();
        drawings.say("first");
        drawings.say("second");
        assert_eq!(drawings.marks.len(), 1);
    }

    #[test]
    fn a_spot_without_a_control_gets_a_circle_of_the_same_size_everywhere() {
        let mut drawings = Drawings::default();
        let spot = StepReport {
            at: Some(Point::new(600.0, 400.0)),
            ..step(1, None)
        };
        drawings.add(&spot, ModeName::Guide);
        for scale in [1.0, 2.0] {
            let page = Page::new((0, 0), (3840, 2160), scale, false);
            let mark = &drawings.on(&page, &ALONE, true).marks[0];
            assert_eq!((mark.shape, mark.area.width), (Shape::Circle, SPOT));
            assert_eq!(mark.area.center().x, 600.0 / scale);
        }
        let drag = StepReport {
            from: Some(Point::new(10.0, 10.0)),
            ..spot
        };
        drawings.add(&drag, ModeName::Guide);
        let mark = &drawings.on(&page(), &ALONE, true).marks[0];
        assert_eq!((mark.shape, mark.from.is_some()), (Shape::Arrow, true));
        // Both ends have to be seen, and it is let go at the last.
        let ends: Vec<_> = drawings.areas().iter().map(|area| area.x).collect();
        assert_eq!(ends, [10.0, 600.0]);
    }

    #[test]
    fn a_spot_is_no_longer_marked_once_the_page_was_scrolled() {
        let spot = StepReport {
            at: Some(Point::new(600.0, 400.0)),
            ..step(1, None)
        };
        let shown = |drawings: &Drawings| {
            let drawing = drawings.on(&page(), &ALONE, true);
            (drawing.marks.len(), drawing.caption.is_some())
        };
        let mut drawings = Drawings::default();
        let explained = StepReport {
            at: spot.at,
            ..explains(None, "one")
        };
        drawings.add(&explained, ModeName::Guide);
        drawings.add(&spot, ModeName::Guide);
        assert_eq!(shown(&drawings), (2, false));
        assert!(drawings.scrolled());
        // What was explained is about something that nobody can point at now.
        assert_eq!(drawings.marks.len(), 1);
        assert_eq!(shown(&drawings), (0, false));
        assert!(drawings.areas().is_empty());
        // Two fingers on a touchpad turn the wheel a hundred times.
        assert!(!drawings.scrolled());
        // The step is said without its place, as long as it waits.
        for _ in 0..LOOKS_WITHOUT {
            drawings.follow(&[], false);
        }
        assert_eq!(shown(&drawings), (0, true));
        // Nothing has moved after all.
        drawings.add(&spot, ModeName::Guide);
        assert_eq!(shown(&drawings), (1, false));

        // A control tells where it is, but not from where it is dragged there.
        let drag = StepReport {
            from: Some(Point::new(10.0, 10.0)),
            ..step(2, Some(button(1, 100.0)))
        };
        drawings.add(&drag, ModeName::Guide);
        assert!(drawings.scrolled());
        let drawing = drawings.on(&page(), &ALONE, true);
        assert_eq!((drawing.marks.len(), drawing.marks[0].from), (1, None));
        assert!(!drawings.scrolled());
    }

    #[test]
    fn words_are_beside_what_lies_over_everything() {
        let mut drawings = Drawings::default();
        drawings.add(&explains(Some(button(1, 100.0)), "Here."), ModeName::Guide);
        drawings.add(&step(1, Some(button(2, 200.0))), ModeName::Guide);
        let start = Rect::new(100.0, 200.0, 800.0, 880.0);
        let besides = |area| Besides {
            on_top: Some(area),
            ..with_bar(BAR)
        };
        let page = Page::new((0, 0), (1920, 1080), 2.0, false);
        let drawing = drawings.on(&page, &besides(Some(start)), true);
        // Nobody would see a frame there.
        assert!(drawing.marks.is_empty() && drawing.pointer.is_none());
        let caption = drawing.caption.unwrap();
        assert_eq!(caption.text.as_deref(), Some("Here.\nSaves it"));
        assert_eq!(caption.number, Some(1));
        assert_eq!(drawing.beside, Some(Rect::new(50.0, 100.0, 400.0, 440.0)));
        // Nobody has looked into it yet.
        let drawing = drawings.on(&page, &besides(None), true);
        assert!(drawing.caption.is_some() && drawing.beside.is_none());
        // The other displays have nothing to say.
        let drawing = drawings.on(&page, &besides(Some(start)), false);
        assert!(drawing.caption.is_none() && drawing.beside.is_none());
    }
}
