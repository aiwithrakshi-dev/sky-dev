//! Reads the controls of a window through the macOS accessibility API.

use std::{
    collections::VecDeque,
    ffi::c_void,
    hash::{Hash, Hasher},
    ptr::{self, NonNull},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXIsProcessTrusted, AXUIElement, AXValue, AXValueType,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFRetained, CFString, CFType, CGPoint, CGSize, ConcreteType,
};
use sky_platform::{
    Accessibility, ElementIds, Found, PlatformError, Rect, Result, Whose, WindowContents,
    is_password_manager,
};

const ACTION: &str = "Reading the window";
const TIME_LIMIT: Duration = Duration::from_secs(2);
const MOST_ELEMENTS: usize = 2000;

#[derive(Default)]
pub struct WindowReader {
    ids: Mutex<ElementIds<Control>>,
}

/// A control in another app. Two are equal if macOS says they are the same.
struct Control(CFRetained<AXUIElement>);

impl PartialEq for Control {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

impl Eq for Control {}

impl Hash for Control {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (*self.0).hash(state);
    }
}

// SAFETY: an accessibility element never changes after it is created, and
// macOS allows using it from any thread.
unsafe impl Send for Control {}

impl Accessibility for WindowReader {
    fn front_window(&self, whose: Whose, token_budget: usize) -> Result<WindowContents> {
        // SAFETY: takes no arguments.
        if !unsafe { AXIsProcessTrusted() } {
            return Err(PlatformError::NotAllowed("read other apps"));
        }
        let workspace = NSWorkspace::sharedWorkspace();
        let app = workspace
            .frontmostApplication()
            .filter(|app| {
                whose == Whose::Anyones
                    || u32::try_from(app.processIdentifier()) != Ok(std::process::id())
            })
            // Sky-Dev has no menu bar of its own, so while its panel is in use
            // the bar still belongs to the app behind it.
            .or_else(|| workspace.menuBarOwningApplication())
            .ok_or(PlatformError::NoWindow)?;
        let name = app
            .localizedName()
            .map(|name| name.to_string())
            .unwrap_or_default();
        if is_password_manager(&name) {
            return Ok(WindowContents::withheld(name));
        }
        // SAFETY: any process number is allowed. Calls to it fail if it is
        // gone.
        let element = unsafe { AXUIElement::new_application(app.processIdentifier()) };
        // SAFETY: a plain setting. Children inherit it.
        let limited = unsafe { element.set_messaging_timeout(0.5) };
        if limited != AXError::Success {
            tracing::debug!(code = limited.0, "could not limit the waiting time");
        }

        let window = attribute(&element, "AXFocusedWindow")
            .or_else(|| attribute(&element, "AXMainWindow"))
            .and_then(cast::<AXUIElement>)
            .ok_or(PlatformError::NoWindow)?;
        let title = text(attribute(&window, "AXTitle"));
        let (elements, truncated) = self
            .ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .snapshot(controls(window)?, token_budget);
        Ok(WindowContents {
            app: name,
            title,
            elements,
            truncated,
        })
    }

    /// macOS has no such windows: one permission covers every app.
    fn blocked_windows(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
}

fn controls(window: CFRetained<AXUIElement>) -> Result<Vec<Found<Control>>> {
    // `AXValue` is not in this list, so a password is never even requested.
    let names = [
        "AXRole",
        "AXSubrole",
        "AXTitle",
        "AXDescription",
        "AXPosition",
        "AXSize",
        "AXEnabled",
        "AXFocused",
        "AXChildren",
    ]
    .map(CFString::from_static_str);
    let names = CFArray::from_retained_objects(&names);

    let deadline = Instant::now() + TIME_LIMIT;
    let mut found = Vec::new();
    let mut waiting = VecDeque::from([window]);
    // Taking from the front and putting children back at the front keeps the
    // reading order.
    while let Some(element) = waiting.pop_front() {
        if found.len() >= MOST_ELEMENTS || Instant::now() > deadline {
            break;
        }
        let mut values: *const CFArray = ptr::null();
        // SAFETY: the names are strings and `values` outlives the call.
        let status = unsafe {
            element.copy_multiple_attribute_values(
                names.as_opaque(),
                AXCopyMultipleAttributeOptions(0),
                NonNull::from(&mut values),
            )
        };
        let Some(values) = NonNull::new(values.cast_mut()).filter(|_| status == AXError::Success)
        else {
            if found.is_empty() {
                return Err(PlatformError::system(
                    ACTION,
                    format!("the app did not answer (error {})", status.0),
                ));
            }
            // This control disappeared while the window was being read.
            continue;
        };
        // SAFETY: the array is ours to release, and holds one object for each
        // name.
        let values: CFRetained<CFArray<CFType>> =
            unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(values)) };
        let value = |index| values.get(index);

        for child in children(value(8)).into_iter().rev() {
            waiting.push_front(child);
        }

        let (role, interactive, has_value) = role(&text(value(0)));
        let secure = text(value(1)) == "AXSecureTextField";
        let label = Some(text(value(2)))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| text(value(3)));
        let position: Option<CGPoint> = number(value(4), AXValueType::CGPoint);
        let size: Option<CGSize> = number(value(5), AXValueType::CGSize);
        let (Some(position), Some(size)) = (position, size) else {
            continue;
        };
        let own_value = if has_value && !secure {
            Some(text(attribute(&element, "AXValue")))
        } else {
            None
        };
        found.push(Found {
            role,
            interactive,
            label,
            value: own_value,
            bounds: Rect::new(position.x, position.y, size.width, size.height),
            // Most controls that cannot be disabled do not say so.
            enabled: flag(value(6)).unwrap_or(true),
            focused: flag(value(7)).unwrap_or(false),
            secure,
            key: Control(element),
        });
    }
    Ok(found)
}

fn attribute(element: &AXUIElement, name: &'static str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = ptr::null();
    // SAFETY: `value` outlives the call.
    let status = unsafe {
        element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value))
    };
    NonNull::new(value.cast_mut())
        .filter(|_| status == AXError::Success)
        // SAFETY: "copy" functions hand over ownership.
        .map(|value| unsafe { CFRetained::from_raw(value) })
}

fn cast<T: ConcreteType>(value: CFRetained<CFType>) -> Option<CFRetained<T>> {
    value.downcast::<T>().ok()
}

fn children(value: Option<CFRetained<CFType>>) -> Vec<CFRetained<AXUIElement>> {
    let Some(list) = value.and_then(cast::<CFArray>) else {
        return Vec::new();
    };
    // SAFETY: accessibility arrays hold CoreFoundation objects.
    let list: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().filter_map(cast::<AXUIElement>).collect()
}

/// Missing attributes and attributes of another type give an empty text.
fn text(value: Option<CFRetained<CFType>>) -> String {
    value
        .and_then(cast::<CFString>)
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn flag(value: Option<CFRetained<CFType>>) -> Option<bool> {
    value.and_then(cast::<CFBoolean>).map(|flag| flag.as_bool())
}

fn number<T: Default>(value: Option<CFRetained<CFType>>, kind: AXValueType) -> Option<T> {
    let value = value.and_then(cast::<AXValue>)?;
    let mut number = T::default();
    let target = NonNull::from(&mut number).cast::<c_void>();
    // SAFETY: both callers pass the type that belongs to `kind`. macOS checks
    // `kind` against the value and writes nothing if they differ.
    unsafe { value.value(kind, target) }.then_some(number)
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
