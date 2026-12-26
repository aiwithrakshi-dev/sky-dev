//! Reads and uses the controls of a window through the macOS accessibility API.

use std::{
    collections::VecDeque,
    iter,
    ptr::{self, NonNull},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXIsProcessTrusted, AXUIElement,
};
use objc2_core_foundation::{CFArray, CFBoolean, CFNumber, CFRetained, CFString, CFType, Type};
use sky_platform::{
    Accessibility, Element, ElementIds, Found, Gesture, Hit, PlatformError, Point, Rect, Result,
    Which, WindowContents, is_password_manager, meant_by_a_click, place_to_click,
};

use crate::{
    apps::{self, Owner},
    ax::{self, Control, KnownWindows, attribute, cast, flag, text},
};

const ACTION: &str = "Reading the window";
const TIME_LIMIT: Duration = Duration::from_secs(2);
const MOST_ELEMENTS: usize = 2000;
/// Apps take a moment to show text they were given.
const SETTLE: Duration = Duration::from_millis(100);
/// How far a control is looked for around what lies on it.
const MOST_LAYERS: usize = 8;
/// How far around it something that scrolls is looked for. Web pages put one
/// box into another many times.
const MOST_BOXES: usize = 60;
/// Shows a part of what is in it.
const SCROLLS: &str = "AXScrollArea";
/// These belong to something and are drawn outside of it.
const FLOATS: [&str; 6] = [
    "AXDialog",
    "AXDrawer",
    "AXMenu",
    "AXPopover",
    "AXSheet",
    "AXWindow",
];
/// How far one step of the wheel scrolls, in points.
const WHEEL_STEP: f64 = 48.0;

pub struct WindowReader {
    pub known: Arc<KnownWindows>,
    ids: Mutex<ElementIds<Control>>,
}

impl WindowReader {
    pub fn new(known: Arc<KnownWindows>) -> Self {
        Self {
            known,
            ids: Mutex::default(),
        }
    }

    fn ids(&self) -> MutexGuard<'_, ElementIds<Control>> {
        self.ids.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn control(&self, id: u32) -> Result<CFRetained<AXUIElement>> {
        self.ids()
            .key(id)
            .map(|control| control.0.clone())
            .ok_or(PlatformError::ControlGone)
    }
}

fn require_permission() -> Result<()> {
    // SAFETY: takes no arguments.
    if !unsafe { AXIsProcessTrusted() } {
        return Err(PlatformError::NotAllowed("read other apps"));
    }
    // For everything in every app. macOS would wait six seconds for one that
    // hangs.
    // SAFETY: a plain setting.
    let limited =
        unsafe { AXUIElement::new_system_wide().set_messaging_timeout(TIME_LIMIT.as_secs_f32()) };
    if limited != AXError::Success {
        tracing::debug!(code = limited.0, "could not limit the waiting time");
    }
    Ok(())
}

impl Accessibility for WindowReader {
    fn read(&self, which: Which) -> Result<WindowContents> {
        require_permission()?;
        let (app, window, menu_bar) = if let Which::Window(id) = which {
            let known = self.known.find(id).ok_or(PlatformError::NoWindow)?;
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(known.process)
                .ok_or(PlatformError::NoWindow)?;
            (app, known.element.0, None)
        } else {
            let app = apps::spotlight()
                .or_else(apps::front)
                .filter(|app| which == Which::InFront || !apps::is_ours(app))
                // Sky-Dev has no menu bar of its own, so while its panel is in
                // use the bar still belongs to the app behind it.
                .or_else(|| NSWorkspace::sharedWorkspace().menuBarOwningApplication())
                .ok_or(PlatformError::NoWindow)?;
            let connection = apps::connect(app.processIdentifier());
            let window = apps::main_window(&connection).ok_or(PlatformError::NoWindow)?;
            let menu_bar = ax::element(attribute(&connection, "AXMenuBar"));
            (app, window, menu_bar)
        };
        let id = self.known.id_of(window.clone(), app.processIdentifier());
        let name = apps::name(&app);
        if is_password_manager(&name) {
            return Ok(WindowContents::withheld(id, name));
        }
        let title = text(attribute(&window, "AXTitle"));
        let mut found = menu_bar.map(menus).unwrap_or_default();
        found.extend(controls(window)?);
        let mut ids = self.ids();
        let secrets = ids.secrets(&mut found);
        Ok(WindowContents {
            window: id,
            app: name,
            title,
            elements: ids.snapshot(found),
            secrets,
        })
    }

    fn read_at(&self, point: Point) -> Result<WindowContents> {
        require_permission()?;
        let process = match apps::who_is_at(point) {
            Some(Owner::Us) => return Err(PlatformError::OwnWindow),
            Some(Owner::App(process)) => process,
            None => return Err(PlatformError::NoWindow),
        };
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(process)
            .ok_or(PlatformError::NoWindow)?;
        let innermost =
            ax::at_point(&apps::connect(process), point).ok_or(PlatformError::NoWindow)?;
        // A menu, for example, is in no window.
        let window =
            ax::element(attribute(&innermost, "AXWindow")).unwrap_or_else(|| innermost.clone());
        let id = self.known.id_of(window.clone(), process);
        let name = apps::name(&app);
        if is_password_manager(&name) {
            return Ok(WindowContents::withheld(id, name));
        }
        let outwards = iter::successors(Some(innermost), |element| {
            ax::element(attribute(element, "AXParent"))
        });
        let found = meant_by_a_click(
            outwards.map_while(|element| Values::of(&element).ok()?.describe(element)),
        );
        let found = found.map(|found| Found {
            // It can be seen at this point, whatever is around it.
            view: view(&found.key.0).filter(|view| view.contains(point)),
            ..found
        });
        Ok(WindowContents {
            window: id,
            app: name,
            title: text(attribute(&window, "AXTitle")),
            elements: self.ids().add(found),
            secrets: Vec::new(),
        })
    }

    fn place_in_sight(&self, control: u32) -> Result<Option<Point>> {
        let bounds = self.check(control)?.bounds;
        if !bounds.has_size() {
            return Ok(None);
        }
        let element = self.control(control)?;
        Ok(place_to_click(bounds, |place| hit(&element, place)))
    }

    fn keep(&self, controls: &[u32]) -> Result<()> {
        self.ids().keep(controls);
        Ok(())
    }

    /// macOS has no such windows: one permission covers every app.
    fn blocked_windows(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn check(&self, control: u32) -> Result<Element> {
        let element = self.control(control)?;
        let values = Values::of(&element).map_err(|status| {
            if status == AXError::CannotComplete {
                // The app is busy, and the control is most likely still there.
                PlatformError::TimedOut(ACTION)
            } else {
                PlatformError::ControlGone
            }
        })?;
        let view = view(&element);
        values
            .describe(element)
            .map(|found| self.ids().again(control, Found { view, ..found }))
            .ok_or(PlatformError::ControlGone)
    }

    fn typing_is_secret(&self) -> Result<bool> {
        require_permission()?;
        // SAFETY: takes no arguments.
        let system = unsafe { AXUIElement::new_system_wide() };
        ax::element(attribute(&system, "AXFocusedUIElement"))
            .map(|focused| is_secure(&focused))
            .ok_or_else(|| PlatformError::system(ACTION, "no control has the keyboard"))
    }

    fn perform(&self, control: u32, gesture: &Gesture) -> Result<()> {
        require_permission()?;
        let element = self.control(control)?;
        let status = match gesture {
            Gesture::Press => press(&element),
            Gesture::Open => ax::act(&element, "AXOpen"),
            Gesture::ShowMenu => ax::act(&element, "AXShowMenu"),
            Gesture::Confirm => ax::act(&element, "AXConfirm"),
            Gesture::Insert(text) => insert(&element, text)?,
            Gesture::Scroll { right, down } => scroll(&element, *right, *down),
        };
        match status {
            // The app is busy with what it was asked to do, for example
            // showing a dialog. The next look at it tells.
            AXError::Success | AXError::CannotComplete => Ok(()),
            AXError::InvalidUIElement => Err(PlatformError::ControlGone),
            other => {
                tracing::debug!(code = other.0, "not possible in the background");
                Err(PlatformError::NeedsControl)
            }
        }
    }
}

fn is_secure(element: &AXUIElement) -> bool {
    text(attribute(element, "AXSubrole")) == "AXSecureTextField"
}

fn press(element: &AXUIElement) -> AXError {
    // Rows and cells are chosen, not pressed.
    let role = text(attribute(element, "AXRole"));
    if ["AXRow", "AXCell"].contains(&role.as_str()) {
        return ax::set(element, "AXSelected", CFBoolean::new(true));
    }
    match ax::act(element, "AXPress") {
        AXError::ActionUnsupported => ax::act(element, "AXPick"),
        status => status,
    }
}

/// Adds text where the text cursor is, or at the end if the app does not say.
fn insert(element: &AXUIElement, addition: &str) -> Result<AXError> {
    // Checked here as well: nothing may get around it.
    if is_secure(element) {
        return Err(PlatformError::PasswordField);
    }
    let before = text(attribute(element, "AXValue"));
    ax::set(element, "AXFocused", CFBoolean::new(true));
    ax::set(element, "AXSelectedText", &CFString::from_str(addition));
    thread::sleep(SETTLE);
    // Some apps accept this and do nothing.
    if text(attribute(element, "AXValue")) != before {
        return Ok(AXError::Success);
    }
    let whole = format!("{before}{addition}");
    let status = ax::set(element, "AXValue", &CFString::from_str(&whole));
    thread::sleep(SETTLE);
    Ok(if text(attribute(element, "AXValue")) == before {
        AXError::AttributeUnsupported
    } else {
        status
    })
}

/// Moves the scroll bar of the nearest area around the control that has one.
fn scroll(element: &AXUIElement, right: i32, down: i32) -> AXError {
    const MOST_PARENTS: usize = 20;
    let (bar, steps, height) = if down == 0 {
        ("AXHorizontalScrollBar", right, false)
    } else {
        ("AXVerticalScrollBar", down, true)
    };
    let length = |element: &AXUIElement| {
        ax::bounds(
            attribute(element, "AXPosition"),
            attribute(element, "AXSize"),
        )
        .map(|bounds| if height { bounds.height } else { bounds.width })
    };

    let mut area: CFRetained<AXUIElement> = Type::retain(element);
    for _ in 0..MOST_PARENTS {
        if let Some(bar) = ax::element(attribute(&area, bar))
            && let Some(visible) = length(&area)
            && let Some(whole) = ax::elements(attribute(&area, "AXContents"))
                .first()
                .and_then(|contents| length(contents))
            && let Some(position) = attribute(&bar, "AXValue")
                .and_then(cast::<CFNumber>)
                .and_then(|value| value.as_f64())
        {
            let hidden = whole - visible;
            if hidden <= 0.0 {
                return AXError::ActionUnsupported;
            }
            let position = position + f64::from(steps) * WHEEL_STEP / hidden;
            let position = CFNumber::new_f64(position.clamp(0.0, 1.0));
            return ax::set(&bar, "AXValue", &position);
        }
        let Some(parent) = ax::element(attribute(&area, "AXParent")) else {
            break;
        };
        area = parent;
    }
    AXError::ActionUnsupported
}

fn controls(window: CFRetained<AXUIElement>) -> Result<Vec<Found<Control>>> {
    let deadline = Instant::now() + TIME_LIMIT;
    let mut found = Vec::new();
    // Each with where it can be seen.
    let mut waiting = VecDeque::from([(window, None)]);
    // Taking from the front and putting children back at the front keeps the
    // reading order.
    while let Some((element, view)) = waiting.pop_front() {
        if found.len() >= MOST_ELEMENTS || Instant::now() > deadline {
            break;
        }
        let values = match Values::of(&element) {
            Ok(values) => values,
            Err(status) if found.is_empty() => {
                return Err(PlatformError::system(
                    ACTION,
                    format!("the app did not answer (error {})", status.0),
                ));
            }
            // This control disappeared while the window was being read.
            Err(_) => continue,
        };
        let (role, bounds) = (text(values.get(0)), values.bounds());
        // A long list has thousands of rows, and shows a few of them.
        let is_out_of_view =
            |bounds: Rect| view.is_some_and(|view| !bounds.within(&view).has_size());
        if role == "AXRow" && bounds.is_some_and(is_out_of_view) {
            continue;
        }
        let inside = view_in(&role, bounds, view);
        for child in values.children().into_iter().rev() {
            waiting.push_front((child, inside));
        }
        found.extend(
            values
                .describe(element)
                .map(|found| Found { view, ..found }),
        );
    }
    Ok(found)
}

/// Where the parts of something can be seen that can itself be seen in `view`.
fn view_in(role: &str, bounds: Option<Rect>, view: Option<Rect>) -> Option<Rect> {
    if FLOATS.contains(&role) {
        return None;
    }
    bounds
        .filter(|bounds| role == SCROLLS && bounds.has_size())
        .map(|bounds| view.map_or(bounds, |view| bounds.within(&view)))
        .or(view)
}

/// Where a control can be seen: in everything around it that scrolls. `None` if
/// nothing does.
fn view(element: &CFRetained<AXUIElement>) -> Option<Rect> {
    let around = |element: &CFRetained<AXUIElement>| ax::element(attribute(element, "AXParent"));
    iter::successors(around(element), around)
        .take(MOST_BOXES)
        .map(|area| (text(attribute(&area, "AXRole")), area))
        .take_while(|(role, _)| !FLOATS.contains(&role.as_str()))
        .filter(|(role, _)| role == SCROLLS)
        .filter_map(|(_, area)| {
            ax::bounds(attribute(&area, "AXPosition"), attribute(&area, "AXSize"))
        })
        .filter(Rect::has_size)
        .reduce(|inner, outer| inner.within(&outer))
}

fn hit(element: &CFRetained<AXUIElement>, place: Point) -> Hit {
    let process = match apps::who_is_at(place) {
        // Whoever clicks there has moved it out of the way before.
        Some(Owner::Us) => return Hit::Control,
        Some(Owner::App(process)) => process,
        None => return Hit::Other,
    };
    let Some(there) = ax::at_point(&apps::connect(process), place) else {
        return Hit::Around;
    };
    let is_in = |start: &CFRetained<AXUIElement>, layers, wanted: &CFRetained<AXUIElement>| {
        iter::successors(Some(start.clone()), |element| {
            ax::element(attribute(element, "AXParent"))
        })
        .take(layers)
        .any(|element| Control(element) == Control(wanted.clone()))
    };
    if is_in(&there, MOST_BOXES, element) {
        Hit::Control
    } else if is_in(element, MOST_LAYERS, &there) {
        Hit::Around
    } else {
        Hit::Other
    }
}

/// The menu bar, and what is in the menu that is open. They belong to the app
/// and are in none of its windows.
fn menus(bar: CFRetained<AXUIElement>) -> Vec<Found<Control>> {
    let deadline = Instant::now() + TIME_LIMIT;
    let mut found = Vec::new();
    let mut waiting = VecDeque::from(ax::elements(attribute(&bar, "AXChildren")));
    while let Some(item) = waiting.pop_front() {
        if found.len() >= MOST_ELEMENTS || Instant::now() > deadline {
            break;
        }
        let Ok(values) = Values::of(&item) else {
            continue;
        };
        // Every app has hundreds of items in menus that are closed.
        if flag(values.get(Values::SELECTED)) == Some(true) {
            for menu in values.children() {
                for item in ax::elements(attribute(&menu, "AXChildren"))
                    .into_iter()
                    .rev()
                {
                    waiting.push_front(item);
                }
            }
        }
        // Lines between items have no name.
        found.extend(values.describe(item).filter(|item| !item.label.is_empty()));
    }
    found
}

/// What macOS says about one control, fetched in one call.
struct Values(CFRetained<CFArray<CFType>>);

impl Values {
    /// `AXValue` is not in this list, so a password is never even requested.
    const NAMES: [&'static str; 11] = [
        "AXRole",
        "AXSubrole",
        "AXTitle",
        "AXDescription",
        "AXPosition",
        "AXSize",
        "AXEnabled",
        "AXFocused",
        "AXChildren",
        "AXSelected",
        "AXExpanded",
    ];
    const SELECTED: usize = 9;

    fn of(element: &AXUIElement) -> std::result::Result<Self, AXError> {
        let names = CFArray::from_retained_objects(&Self::NAMES.map(CFString::from_static_str));
        let mut values: *const CFArray = ptr::null();
        // SAFETY: the names are strings and `values` outlives the call.
        let status = unsafe {
            element.copy_multiple_attribute_values(
                names.as_opaque(),
                AXCopyMultipleAttributeOptions(0),
                NonNull::from(&mut values),
            )
        };
        NonNull::new(values.cast_mut())
            .filter(|_| status == AXError::Success)
            // SAFETY: the array is ours to release, and holds one object for
            // each name.
            .map(|values| Self(unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(values)) }))
            .ok_or(status)
    }

    fn get(&self, index: usize) -> Option<CFRetained<CFType>> {
        self.0.get(index)
    }

    fn children(&self) -> Vec<CFRetained<AXUIElement>> {
        ax::elements(self.get(8))
    }

    fn bounds(&self) -> Option<Rect> {
        ax::bounds(self.get(4), self.get(5))
    }

    /// Ticked, chosen or unfolded. `None` for something that never is.
    fn is_on(&self, role: &str, element: &AXUIElement) -> Option<bool> {
        if ["checkbox", "radio button"].contains(&role) {
            return attribute(element, "AXValue")
                .and_then(cast::<CFNumber>)
                .and_then(|value| value.as_i32())
                .map(|value| value == 1);
        }
        flag(self.get(10)).or_else(|| flag(self.get(Self::SELECTED)))
    }

    /// `None` for something that has no place on the screen.
    fn describe(&self, element: CFRetained<AXUIElement>) -> Option<Found<Control>> {
        let (role, interactive, has_value) = role(&text(self.get(0)));
        let secure = text(self.get(1)) == "AXSecureTextField";
        let label = Some(text(self.get(2)))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| text(self.get(3)));
        let bounds = self.bounds()?;
        let value = (has_value && !secure).then(|| text(attribute(&element, "AXValue")));
        // On a Mac the words of a text are its value. Everywhere else they are
        // its name, and the safety gate goes by names.
        let label = match &value {
            Some(words) if role == "text" && label.is_empty() => words.clone(),
            _ => label,
        };
        Some(Found {
            role,
            interactive,
            label,
            value,
            bounds,
            view: None,
            // Most controls that cannot be disabled do not say so.
            enabled: flag(self.get(6)).unwrap_or(true),
            focused: flag(self.get(7)).unwrap_or(false),
            on: self.is_on(role, &element),
            secure,
            ordinary: false,
            key: Control(element),
        })
    }
}

/// The name a model sees, whether the control reacts to the user, and whether
/// its value is worth asking for.
fn role(name: &str) -> (&'static str, bool, bool) {
    match name {
        "AXButton" | "AXMenuButton" | "AXDisclosureTriangle" => ("button", true, false),
        "AXCheckBox" => ("checkbox", true, false),
        "AXRadioButton" => ("radio button", true, false),
        "AXComboBox" | "AXPopUpButton" => ("combo box", true, true),
        "AXTextField" | "AXTextArea" | "AXSearchField" => ("text field", true, true),
        "AXLink" => ("link", true, false),
        "AXMenuItem" | "AXMenuBarItem" => ("menu item", true, false),
        "AXRow" => ("row", true, false),
        "AXSlider" => ("slider", true, true),
        "AXIncrementor" => ("spinner", true, true),
        "AXWebArea" => ("document", true, false),
        // On macOS the text itself is the value.
        "AXStaticText" | "AXHeading" => ("text", false, true),
        "AXImage" => ("image", false, false),
        "AXProgressIndicator" => ("progress bar", false, false),
        "AXWindow" | "AXSheet" | "AXDialog" => ("window", false, false),
        _ => ("group", false, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn something_that_scrolls_shows_a_part_of_what_is_in_it() {
        let list = Rect::new(0.0, 100.0, 300.0, 400.0);
        let page = Rect::new(50.0, 300.0, 400.0, 900.0);
        let both = Rect::new(50.0, 300.0, 250.0, 200.0);
        let nothing = Rect::new(0.0, 0.0, 0.0, 0.0);
        for (role, bounds, view, inside) in [
            (SCROLLS, Some(list), None, Some(list)),
            (SCROLLS, Some(page), Some(list), Some(both)),
            // Some apps do not say how large it is.
            (SCROLLS, Some(nothing), Some(list), Some(list)),
            (SCROLLS, None, None, None),
            ("AXGroup", Some(page), Some(list), Some(list)),
            ("AXTextArea", Some(page), None, None),
            // A bubble at a row of the list is drawn beside the list.
            ("AXPopover", Some(page), Some(list), None),
            ("AXSheet", Some(page), Some(list), None),
        ] {
            assert_eq!(view_in(role, bounds, view), inside, "{role} {bounds:?}");
        }
    }
}
