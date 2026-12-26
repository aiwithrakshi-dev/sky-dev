//! Small helpers around the accessibility API.

use std::{
    ffi::c_void,
    hash::{Hash, Hasher},
    ptr::{self, NonNull},
    sync::{Mutex, MutexGuard, PoisonError},
};

use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFRetained, CFString, CFType, CGPoint, CGSize, ConcreteType,
};
use sky_platform::{Point, Rect, WindowId};

/// Something in another app. Two are equal if macOS says they are the same.
#[derive(Clone)]
pub struct Control(pub CFRetained<AXUIElement>);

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

/// macOS does not number the windows of other apps, so this does.
#[derive(Default)]
pub struct KnownWindows(Mutex<Vec<KnownWindow>>);

#[derive(Clone)]
pub struct KnownWindow {
    pub id: WindowId,
    pub process: i32,
    pub element: Control,
}

impl KnownWindows {
    /// The oldest are forgotten after this many.
    const MOST: usize = 500;

    fn list(&self) -> MutexGuard<'_, Vec<KnownWindow>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn id_of(&self, element: CFRetained<AXUIElement>, process: i32) -> WindowId {
        let element = Control(element);
        let mut list = self.list();
        if let Some(known) = list.iter().find(|known| known.element == element) {
            return known.id;
        }
        let id = WindowId(list.last().map_or(0, |last| last.id.0) + 1);
        if list.len() == Self::MOST {
            list.remove(0);
        }
        list.push(KnownWindow {
            id,
            process,
            element,
        });
        id
    }

    pub fn find(&self, id: WindowId) -> Option<KnownWindow> {
        self.list().iter().find(|known| known.id == id).cloned()
    }
}

pub fn attribute(element: &AXUIElement, name: &'static str) -> Option<CFRetained<CFType>> {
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

/// Whatever an app has at a point of the screen. Never ask our own app: see
/// [`who_is_at`](crate::apps::who_is_at).
pub fn at_point(app: &AXUIElement, point: Point) -> Option<CFRetained<AXUIElement>> {
    let mut element: *const AXUIElement = ptr::null();
    // SAFETY: `element` outlives the call.
    let status = unsafe {
        app.copy_element_at_position(point.x as f32, point.y as f32, NonNull::from(&mut element))
    };
    NonNull::new(element.cast_mut())
        .filter(|_| status == AXError::Success)
        // SAFETY: "copy" functions hand over ownership.
        .map(|element| unsafe { CFRetained::from_raw(element) })
}

/// Whether an app does not answer in time. Without this it would look as if it
/// had no window.
pub fn is_busy(app: &AXUIElement) -> bool {
    let mut value: *const CFType = ptr::null();
    let name = CFString::from_static_str("AXRole");
    // SAFETY: `value` outlives the call.
    let status = unsafe { app.copy_attribute_value(&name, NonNull::from(&mut value)) };
    if let Some(value) = NonNull::new(value.cast_mut()) {
        // SAFETY: "copy" functions hand over ownership, and this gives it back.
        drop(unsafe { CFRetained::from_raw(value) });
    }
    status == AXError::CannotComplete
}

/// Whether something is still there. What macOS once gave out about a window of
/// another space goes on answering, and about one that was closed it does not.
pub fn is_there(element: &AXUIElement) -> bool {
    attribute(element, "AXRole").is_some()
}

/// The process that something belongs to.
pub fn process(element: &AXUIElement) -> Option<i32> {
    let mut process = 0;
    // SAFETY: `process` outlives the call.
    let status = unsafe { element.pid(NonNull::from(&mut process)) };
    (status == AXError::Success).then_some(process)
}

pub fn set(element: &AXUIElement, name: &'static str, value: &CFType) -> AXError {
    // SAFETY: macOS checks the type of the value itself.
    unsafe { element.set_attribute_value(&CFString::from_static_str(name), value) }
}

pub fn act(element: &AXUIElement, action: &'static str) -> AXError {
    // SAFETY: the action is a valid text. An unknown one gives an error.
    unsafe { element.perform_action(&CFString::from_static_str(action)) }
}

pub fn cast<T: ConcreteType>(value: CFRetained<CFType>) -> Option<CFRetained<T>> {
    value.downcast::<T>().ok()
}

pub fn element(value: Option<CFRetained<CFType>>) -> Option<CFRetained<AXUIElement>> {
    value.and_then(cast::<AXUIElement>)
}

pub fn elements(value: Option<CFRetained<CFType>>) -> Vec<CFRetained<AXUIElement>> {
    let Some(list) = value.and_then(cast::<CFArray>) else {
        return Vec::new();
    };
    // SAFETY: accessibility arrays hold CoreFoundation objects.
    let list: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().filter_map(cast::<AXUIElement>).collect()
}

/// Missing attributes and attributes of another type give an empty text.
pub fn text(value: Option<CFRetained<CFType>>) -> String {
    value
        .and_then(cast::<CFString>)
        .map(|text| text.to_string())
        .unwrap_or_default()
}

pub fn flag(value: Option<CFRetained<CFType>>) -> Option<bool> {
    value.and_then(cast::<CFBoolean>).map(|flag| flag.as_bool())
}

pub fn bounds(
    position: Option<CFRetained<CFType>>,
    size: Option<CFRetained<CFType>>,
) -> Option<Rect> {
    let position: CGPoint = number(position, AXValueType::CGPoint)?;
    let size: CGSize = number(size, AXValueType::CGSize)?;
    Some(Rect::new(position.x, position.y, size.width, size.height))
}

fn number<T: Default>(value: Option<CFRetained<CFType>>, kind: AXValueType) -> Option<T> {
    let value = value.and_then(cast::<AXValue>)?;
    let mut number = T::default();
    let target = NonNull::from(&mut number).cast::<c_void>();
    // SAFETY: both callers pass the type that belongs to `kind`. macOS checks
    // `kind` against the value and writes nothing if they differ.
    unsafe { value.value(kind, target) }.then_some(number)
}
