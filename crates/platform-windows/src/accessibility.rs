//! Reads the controls of a window through UI Automation.

use std::{
    hash::{Hash, Hasher},
    iter, thread,
    time::{Duration, Instant},
};

use sky_platform::{
    Accessibility, Element, ElementIds, Found, Gesture, Hit, PlatformError, Point, Rect, Result,
    Which, WindowContents, is_password_manager, meant_by_a_click, place_to_click,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY},
            Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::VARIANT,
        },
        UI::{
            Accessibility::*,
            Controls::EM_REPLACESEL,
            WindowsAndMessaging::{
                ES_READONLY, GWL_STYLE, GetForegroundWindow, GetWindowLongW, SMTO_ABORTIFHUNG,
                SendMessageTimeoutW,
            },
        },
    },
    core::{BSTR, HRESULT, HSTRING, Interface},
};

use crate::{
    failed,
    open_windows::{self, title},
    process,
    worker::Worker,
};

const ACTION: &str = "Reading the window";
const TIME_LIMIT: Duration = Duration::from_secs(2);
const MOST_ELEMENTS: i32 = 2000;
/// Something in the window went away while it was read. A window that is just
/// opening does that.
const CHANGED: HRESULT = HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32);
/// How long a window may go on changing.
const TIME_TO_SETTLE: Duration = Duration::from_millis(1500);
const READ_AGAIN: Duration = Duration::from_millis(100);
/// How far a control is looked for around what lies on it.
const MOST_LAYERS: usize = 8;
/// Only a part of a control larger than this may be in view, in pixels. Asking
/// what is around it takes some milliseconds.
const LARGE: (f64, f64) = (300.0, 100.0);
/// How far around it something that scrolls is looked for. Web pages put one
/// box into another many times.
const MOST_BOXES: usize = 40;

pub struct WindowReader {
    worker: Worker<Reader>,
}

#[derive(Default)]
struct Reader {
    automation: Option<IUIAutomation2>,
    ids: ElementIds<Control>,
}

/// How much of a window to read.
#[derive(Clone, Copy)]
enum Extent {
    Controls,
    /// Only the control that has the keyboard. One question to the app
    /// instead of one about everything in its window.
    Focus,
}

/// A control in another app.
#[derive(Clone)]
struct Control {
    /// Windows' own identity for it.
    id: Vec<i32>,
    element: IUIAutomationElement,
}

impl PartialEq for Control {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Control {}

impl Hash for Control {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl WindowReader {
    pub fn start() -> Self {
        Self {
            worker: Worker::start(ACTION),
        }
    }
}

impl Accessibility for WindowReader {
    fn read(&self, which: Which) -> Result<WindowContents> {
        self.worker.run(TIME_LIMIT * 3, move |reader| {
            reader.read(which, Extent::Controls)
        })
    }

    fn read_focus(&self, which: Which) -> Result<WindowContents> {
        self.worker.run(TIME_LIMIT * 2, move |reader| {
            reader.read(which, Extent::Focus)
        })
    }

    fn read_at(&self, point: Point) -> Result<WindowContents> {
        self.worker
            .run(TIME_LIMIT * 2, move |reader| reader.read_at(point))
    }

    fn check(&self, control: u32) -> Result<Element> {
        self.worker
            .run(TIME_LIMIT * 2, move |reader| reader.check(control))
    }

    fn place_in_sight(&self, control: u32) -> Result<Option<Point>> {
        self.worker
            .run(TIME_LIMIT * 2, move |reader| reader.place_in_sight(control))
    }

    fn keep(&self, controls: &[u32]) -> Result<()> {
        let controls = controls.to_vec();
        self.worker.run(TIME_LIMIT, move |reader| {
            reader.ids.keep(&controls);
            Ok(())
        })
    }

    fn typing_is_secret(&self) -> Result<bool> {
        self.worker.run(TIME_LIMIT * 2, |reader| {
            let automation = reader.automation()?;
            // SAFETY: used on the thread that fetched it.
            unsafe { automation.GetFocusedElement() }
                // SAFETY: as above.
                .and_then(|element| unsafe { element.CurrentIsPassword() })
                .map(windows::core::BOOL::as_bool)
                .map_err(failed(ACTION))
        })
    }

    fn perform(&self, control: u32, gesture: &Gesture) -> Result<()> {
        let gesture = gesture.clone();
        self.worker.run(TIME_LIMIT * 3, move |reader| {
            let element = &reader.control(control)?.element;
            // SAFETY: used on the thread that fetched it.
            match unsafe { perform(element, &gesture) } {
                // The app is busy with what it was asked to do, for example
                // showing a dialog. The next look at it tells.
                Err(error) if error.code().0 as u32 == UIA_E_TIMEOUT => Ok(()),
                Err(error) if error.code().0 as u32 == UIA_E_ELEMENTNOTAVAILABLE => {
                    Err(PlatformError::ControlGone)
                }
                Err(error) => {
                    tracing::debug!(%error, "not possible in the background");
                    Err(PlatformError::NeedsControl)
                }
                Ok(()) => Ok(()),
            }
        })
    }

    fn blocked_windows(&self) -> Result<Vec<String>> {
        Ok(open_windows::shown()?
            .into_iter()
            .filter(|window| !title(*window).is_empty())
            .filter(|window| process::has_more_rights_than_us(process::id_of(*window)))
            .map(title)
            .collect())
    }
}

impl Reader {
    fn automation(&mut self) -> Result<&IUIAutomation2> {
        Ok(match &mut self.automation {
            Some(automation) => automation,
            empty => empty.insert(connect().map_err(failed(ACTION))?),
        })
    }

    fn control(&self, id: u32) -> Result<&Control> {
        self.ids.key(id).ok_or(PlatformError::ControlGone)
    }

    fn check(&mut self, id: u32) -> Result<Element> {
        let known = self.control(id)?.element.clone();
        let automation = self.automation()?;
        // SAFETY: used on the thread that fetched it.
        let mut found = unsafe {
            cache_request(automation)
                .and_then(|request| control(&known.BuildUpdatedCache(&request)?))
        }
        .map_err(|error| {
            if error.code().0 as u32 == UIA_E_TIMEOUT {
                // The app is busy, and the control is most likely still there.
                PlatformError::TimedOut(ACTION)
            } else {
                // Whatever the reason, it cannot be used like this.
                PlatformError::ControlGone
            }
        })?;
        // `false` if the app does not say.
        //
        // SAFETY: as above.
        let is_hidden =
            unsafe { known.CurrentIsOffscreen() }.is_ok_and(windows::core::BOOL::as_bool);
        if is_hidden {
            found.bounds = Rect::new(found.bounds.x, found.bounds.y, 0.0, 0.0);
        } else {
            found.view = view(automation, &known, found.bounds);
        }
        Ok(self.ids.again(id, found))
    }

    fn place_in_sight(&mut self, id: u32) -> Result<Option<Point>> {
        let bounds = self.check(id)?.bounds;
        if !bounds.has_size() {
            return Ok(None);
        }
        let control = self.control(id)?.clone();
        let automation = self.automation()?;
        Ok(place_to_click(bounds, |place| {
            hit(automation, &control, place)
        }))
    }

    fn read_at(&mut self, point: Point) -> Result<WindowContents> {
        let (inner, window) = open_windows::at(point).ok_or(PlatformError::NoWindow)?;
        if open_windows::is_ours(window) {
            return Err(PlatformError::OwnWindow);
        }
        let process = process::id_of(window);
        let app = open_windows::app(window);
        if is_password_manager(&app) {
            return Ok(WindowContents::withheld(open_windows::id(window), app));
        }
        // Windows' modern apps, and pages inside other apps, run in a process
        // of their own.
        let found = at_point(self.automation()?, point, [process, process::id_of(inner)]);
        Ok(WindowContents {
            window: open_windows::id(window),
            app,
            title: title(window),
            elements: self.ids.add(found),
            secrets: Vec::new(),
        })
    }

    fn read(&mut self, which: Which, extent: Extent) -> Result<WindowContents> {
        let deadline = Instant::now() + TIME_TO_SETTLE;
        loop {
            match self.read_once(which, extent)? {
                Ok(contents) => return Ok(contents),
                Err(changed) if Instant::now() >= deadline => {
                    return Err(failed(ACTION)(changed));
                }
                Err(_) => thread::sleep(READ_AGAIN),
            }
        }
    }

    /// The inner error is [`CHANGED`]: reading the window again may work.
    fn read_once(
        &mut self,
        which: Which,
        extent: Extent,
    ) -> Result<windows::core::Result<WindowContents>> {
        // SAFETY: takes no arguments.
        let front = unsafe { GetForegroundWindow() };
        let window = match which {
            Which::Window(id) => open_windows::handle(id),
            // Without any window in front as well: the pictures show the one
            // that was there last, and it may have fields for a password.
            Which::BehindOurs
                if front.is_invalid() || process::id_of(front) == std::process::id() =>
            {
                open_windows::behind_ours()?
            }
            Which::InFront | Which::BehindOurs => front,
        };
        if window.is_invalid() {
            return Err(PlatformError::NoWindow);
        }
        let app = open_windows::app(window);
        if is_password_manager(&app) {
            return Ok(Ok(WindowContents::withheld(open_windows::id(window), app)));
        }
        let automation = self.automation()?;
        let mut contents = WindowContents {
            window: open_windows::id(window),
            app,
            title: title(window),
            elements: Vec::new(),
            secrets: Vec::new(),
        };
        match extent {
            Extent::Controls => {
                let mut found = opened(automation, window);
                match controls(automation, window) {
                    Ok(behind) => found.extend(behind),
                    Err(error) if error.code() == CHANGED => return Ok(Err(error)),
                    Err(error) => return Err(failed(ACTION)(error)),
                }
                contents.secrets = self.ids.secrets(&mut found);
                contents.elements = self.ids.snapshot(found);
            }
            // The keyboard is in the window in front, and nowhere else.
            Extent::Focus if window == front => {
                let found = focused(automation);
                contents.elements = self.ids.add(found);
            }
            Extent::Focus => {}
        }
        Ok(Ok(contents))
    }
}

fn connect() -> windows::core::Result<IUIAutomation2> {
    // SAFETY: COM is running on this thread.
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        let limit = TIME_LIMIT.as_millis() as u32;
        automation.SetConnectionTimeout(limit)?;
        automation.SetTransactionTimeout(limit)?;
        Ok(automation)
    }
}

/// Fetching everything in one call matters: each call to another app takes
/// around a millisecond.
///
/// # Safety
///
/// Must run on the thread that made `automation`.
unsafe fn cache_request(
    automation: &IUIAutomation2,
) -> windows::core::Result<IUIAutomationCacheRequest> {
    // SAFETY: the caller is on the right thread.
    unsafe {
        let request = automation.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsPasswordPropertyId,
            UIA_IsEnabledPropertyId,
            UIA_HasKeyboardFocusPropertyId,
            UIA_ProcessIdPropertyId,
            UIA_ToggleToggleStatePropertyId,
            UIA_SelectionItemIsSelectedPropertyId,
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
        ] {
            request.AddProperty(property)?;
        }
        Ok(request)
    }
}

/// What is in the menus and lists that the window has opened. One that closes
/// while it is read is left out.
fn opened(automation: &IUIAutomation2, window: HWND) -> Vec<Found<Control>> {
    open_windows::opened_by(window)
        .into_iter()
        .filter_map(|menu| {
            controls(automation, menu)
                .inspect_err(|error| tracing::debug!(%error, "could not read an open menu"))
                .ok()
        })
        .flatten()
        .collect()
}

fn controls(
    automation: &IUIAutomation2,
    window: HWND,
) -> windows::core::Result<Vec<Found<Control>>> {
    // SAFETY: every object comes from UI Automation and is used on its thread.
    let list = unsafe {
        let request = cache_request(automation)?;
        let on_screen =
            automation.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        let wanted =
            automation.CreateAndCondition(&automation.ControlViewCondition()?, &on_screen)?;
        automation.ElementFromHandle(window)?.FindAllBuildCache(
            TreeScope_Subtree,
            &wanted,
            &request,
        )?
    };

    let deadline = Instant::now() + TIME_LIMIT;
    // SAFETY: as above.
    let count = unsafe { list.Length()? }.min(MOST_ELEMENTS);
    Ok((0..count)
        .take_while(|_| Instant::now() < deadline)
        // A control that disappeared while being read is left out.
        .filter_map(|index| unsafe { control(&list.GetElement(index).ok()?).ok() })
        .map(|found| Found {
            // The ones that people click in the middle of, although a window
            // rarely shows all of a long text.
            view: ["text field", "document"]
                .contains(&found.role)
                .then(|| view(automation, &found.key.element, found.bounds))
                .flatten(),
            ..found
        })
        .collect())
}

/// Where a large control can be seen: in everything around it that scrolls.
/// `None` if nothing does, or if it is so small that either all of it is in
/// view or nothing.
fn view(automation: &IUIAutomation2, element: &IUIAutomationElement, bounds: Rect) -> Option<Rect> {
    if bounds.width <= LARGE.0 && bounds.height <= LARGE.1 {
        return None;
    }
    // SAFETY: every object comes from UI Automation and is used on its thread.
    let (request, walker) = unsafe {
        let request = automation.CreateCacheRequest().ok()?;
        for property in [
            UIA_BoundingRectanglePropertyId,
            UIA_IsScrollPatternAvailablePropertyId,
        ] {
            request.AddProperty(property).ok()?;
        }
        (request, automation.RawViewWalker().ok()?)
    };
    let around = |element: &IUIAutomationElement| {
        // SAFETY: as above.
        unsafe { walker.GetParentElementBuildCache(element, &request) }.ok()
    };
    let scrolls = |area: &IUIAutomationElement| {
        // SAFETY: as above.
        unsafe { area.GetCachedPropertyValue(UIA_IsScrollPatternAvailablePropertyId) }
            .is_ok_and(|scrolls| bool::try_from(&scrolls).unwrap_or_default())
    };
    iter::successors(around(element), around)
        .take(MOST_BOXES)
        .filter(scrolls)
        // SAFETY: as above.
        .filter_map(|area| unsafe { area.CachedBoundingRectangle() }.ok())
        .map(rect)
        .filter(Rect::has_size)
        .reduce(|inner, outer| inner.within(&outer))
        // Windows says when a control is scrolled away. One that is not may be
        // drawn outside of what is around it.
        .filter(|view| bounds.within(view).has_size())
}

fn hit(automation: &IUIAutomation2, control: &Control, place: Point) -> Hit {
    match open_windows::at(place) {
        // Whoever clicks there has moved it out of the way before.
        Some((_, window)) if open_windows::is_ours(window) => return Hit::Control,
        Some(_) => {}
        None => return Hit::Other,
    }
    // SAFETY: every object comes from UI Automation and is used on its thread.
    let hit = unsafe {
        automation
            .ElementFromPoint(open_windows::pixel(place))
            .and_then(|there| {
                let walker = automation.ControlViewWalker()?;
                let is_in = |start: &IUIAutomationElement, layers, wanted: &[i32]| {
                    iter::successors(Some(start.clone()), |element| {
                        walker.GetParentElement(element).ok()
                    })
                    .take(layers)
                    .any(|element| runtime_id(&element).is_ok_and(|id| id == wanted))
                };
                Ok(if is_in(&there, MOST_BOXES, &control.id) {
                    Hit::Control
                } else if is_in(&control.element, MOST_LAYERS, &runtime_id(&there)?) {
                    Hit::Around
                } else {
                    Hit::Other
                })
            })
    };
    hit.unwrap_or(Hit::Around)
}

fn rect(bounds: RECT) -> Rect {
    Rect::new(
        bounds.left.into(),
        bounds.top.into(),
        (bounds.right - bounds.left).into(),
        (bounds.bottom - bounds.top).into(),
    )
}

/// The control that has the keyboard. `None` if the app does not say, which
/// the safety gate treats as not knowing.
fn focused(automation: &IUIAutomation2) -> Option<Found<Control>> {
    // SAFETY: every object comes from UI Automation and is used on its thread.
    let found = unsafe {
        cache_request(automation)
            .and_then(|request| automation.GetFocusedElementBuildCache(&request))
            .and_then(|element| control(&element))
    };
    found
        .inspect_err(|error| tracing::debug!(%error, "could not tell what has the keyboard"))
        .ok()
}

/// What a click at a point is about. `None` if the app does not say, which the
/// safety gate treats as not knowing, or if what is there belongs to none of
/// these processes: then it is not in the window that gets the click.
fn at_point(
    automation: &IUIAutomation2,
    point: Point,
    processes: [u32; 2],
) -> Option<Found<Control>> {
    // SAFETY: every object comes from UI Automation and is used on its thread.
    let innermost = unsafe {
        cache_request(automation).and_then(|request| {
            let walker = automation.ControlViewWalker()?;
            let mut element =
                automation.ElementFromPointBuildCache(open_windows::pixel(point), &request)?;
            // It may be a detail of a control that is none by itself.
            if element.CachedControlType().is_err() {
                element = walker.NormalizeElementBuildCache(&element, &request)?;
            }
            Ok((element.CachedProcessId()?, element, request, walker))
        })
    };
    let (process, innermost, request, walker) = innermost
        .inspect_err(|error| tracing::debug!(%error, "could not tell what is at a point"))
        .ok()?;
    if !u32::try_from(process).is_ok_and(|process| processes.contains(&process)) {
        return None;
    }
    let outwards = iter::successors(Some(innermost), |element| {
        // SAFETY: as above.
        unsafe { walker.GetParentElementBuildCache(element, &request) }.ok()
    });
    // SAFETY: as above.
    let found = meant_by_a_click(outwards.map_while(|element| unsafe { control(&element) }.ok()))?;
    let view = view(automation, &found.key.element, found.bounds);
    Some(Found {
        // It can be seen at this point, whatever is around it.
        view: view.filter(|view| view.contains(point)),
        ..found
    })
}

/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn control(element: &IUIAutomationElement) -> windows::core::Result<Found<Control>> {
    // SAFETY: the caller is on the right thread.
    unsafe {
        let kind = element.CachedControlType()?;
        let (role, interactive) = role(kind);
        let secure = element.CachedIsPassword()?.as_bool();
        let bounds = element.CachedBoundingRectangle()?;
        // Asked for separately, so a password is never even requested.
        let value = if !secure && has_value(kind) {
            element
                .GetCurrentPropertyValue(UIA_ValueValuePropertyId)
                .ok()
                .and_then(|value| BSTR::try_from(&value).ok())
                .map(|value| value.to_string())
        } else {
            None
        };
        Ok(Found {
            key: Control {
                id: runtime_id(element)?,
                element: element.clone(),
            },
            role,
            interactive,
            label: element.CachedName()?.to_string(),
            value,
            bounds: rect(bounds),
            view: None,
            enabled: element.CachedIsEnabled()?.as_bool(),
            focused: element.CachedHasKeyboardFocus()?.as_bool(),
            on: is_on(element),
            secure,
            ordinary: false,
        })
    }
}

/// Ticked, chosen or unfolded. `None` for a control that never is.
///
/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn is_on(element: &IUIAutomationElement) -> Option<bool> {
    // Without `true`, a control that has no such state would seem to be off.
    // SAFETY: the caller is on the right thread.
    let state = |property| unsafe { element.GetCachedPropertyValueEx(property, true) }.ok();
    let number = |property| state(property).and_then(|value| i32::try_from(&value).ok());
    number(UIA_ToggleToggleStatePropertyId)
        .map(|ticked| ticked == ToggleState_On.0)
        .or_else(|| {
            state(UIA_SelectionItemIsSelectedPropertyId)
                .and_then(|chosen| bool::try_from(&chosen).ok())
        })
        .or_else(|| {
            number(UIA_ExpandCollapseExpandCollapseStatePropertyId)
                .filter(|unfolded| *unfolded != ExpandCollapseState_LeafNode.0)
                .map(|unfolded| unfolded == ExpandCollapseState_Expanded.0)
        })
}

/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn runtime_id(element: &IUIAutomationElement) -> windows::core::Result<Vec<i32>> {
    // SAFETY: the array belongs to us until it is destroyed, and is only read
    // within its own bounds.
    unsafe {
        let array: *mut SAFEARRAY = element.GetRuntimeId()?;
        let numbers = || -> windows::core::Result<Vec<i32>> {
            (SafeArrayGetLBound(array, 1)?..=SafeArrayGetUBound(array, 1)?)
                .map(|index| {
                    let mut number = 0_i32;
                    SafeArrayGetElement(array, &raw const index, (&raw mut number).cast())?;
                    Ok(number)
                })
                .collect()
        };
        let result = numbers();
        SafeArrayDestroy(array)?;
        result
    }
}

/// Asks the app itself, so neither the pointer nor the keyboard is used.
///
/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn perform(element: &IUIAutomationElement, gesture: &Gesture) -> windows::core::Result<()> {
    // SAFETY: the caller is on the right thread.
    unsafe {
        match gesture {
            Gesture::Press => press(element),
            Gesture::Open => pattern::<IUIAutomationInvokePattern>(element, UIA_InvokePatternId)
                .and_then(|pattern| pattern.Invoke())
                .or_else(|_| default_action(element)),
            Gesture::ShowMenu => element.cast::<IUIAutomationElement3>()?.ShowContextMenu(),
            Gesture::Insert(text) => {
                // Checked here as well: nothing may get around it.
                if element.CurrentIsPassword()?.as_bool() {
                    return Err(impossible());
                }
                let text = text.replace('\n', "\r\n");
                let Ok(pattern) = pattern::<IUIAutomationValuePattern>(element, UIA_ValuePatternId)
                else {
                    return insert_directly(element, &text);
                };
                if pattern.CurrentIsReadOnly()?.as_bool() {
                    return Err(impossible());
                }
                let before = pattern.CurrentValue()?.to_string();
                pattern.SetValue(&BSTR::from(format!("{before}{text}")))
            }
            Gesture::Confirm => Err(impossible()),
            Gesture::Scroll { right, down } => scroll(element, *right, *down),
        }
    }
}

/// Windows' own text boxes for longer texts, such as the one in Notepad, take
/// text as a message.
///
/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn insert_directly(element: &IUIAutomationElement, text: &str) -> windows::core::Result<()> {
    // SAFETY: the caller is on the right thread. Windows copies the text of
    // this message to the other program, and `text` outlives the call.
    unsafe {
        let window = element.CurrentNativeWindowHandle()?;
        let class = element.CurrentClassName()?.to_string();
        let known = class == "Edit" || class.starts_with("RichEdit");
        let read_only = GetWindowLongW(window, GWL_STYLE) & ES_READONLY != 0;
        if window.is_invalid() || !known || read_only {
            return Err(impossible());
        }
        let text = HSTRING::from(text);
        const CAN_BE_UNDONE: WPARAM = WPARAM(1);
        let sent = SendMessageTimeoutW(
            window,
            EM_REPLACESEL,
            CAN_BE_UNDONE,
            LPARAM(text.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            TIME_LIMIT.as_millis() as u32,
            None,
        );
        if sent.0 == 0 {
            return Err(windows::core::Error::from_thread());
        }
        Ok(())
    }
}

/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn press(element: &IUIAutomationElement) -> windows::core::Result<()> {
    // SAFETY: the caller is on the right thread.
    unsafe {
        let toggle = || {
            pattern::<IUIAutomationTogglePattern>(element, UIA_TogglePatternId)
                .and_then(|pattern| pattern.Toggle())
        };
        let select = || {
            pattern::<IUIAutomationSelectionItemPattern>(element, UIA_SelectionItemPatternId)
                .and_then(|pattern| pattern.Select())
        };
        let invoke = || {
            pattern::<IUIAutomationInvokePattern>(element, UIA_InvokePatternId)
                .and_then(|pattern| pattern.Invoke())
        };
        let unfold = || {
            let pattern: IUIAutomationExpandCollapsePattern =
                pattern(element, UIA_ExpandCollapsePatternId)?;
            if pattern.CurrentExpandCollapseState()? == ExpandCollapseState_Expanded {
                pattern.Collapse()
            } else {
                pattern.Expand()
            }
        };
        let kind = element.CurrentControlType()?;
        if kind == UIA_CheckBoxControlTypeId {
            toggle().or_else(|_| default_action(element))
        } else if [
            UIA_RadioButtonControlTypeId,
            UIA_TabItemControlTypeId,
            UIA_ListItemControlTypeId,
            UIA_DataItemControlTypeId,
            UIA_TreeItemControlTypeId,
        ]
        .contains(&kind)
        {
            // Invoking these would open them, like a double click.
            select().or_else(|_| default_action(element))
        } else {
            invoke()
                .or_else(|_| unfold())
                .or_else(|_| toggle())
                .or_else(|_| default_action(element))
        }
    }
}

/// What the app itself considers the main action of a control.
///
/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn default_action(element: &IUIAutomationElement) -> windows::core::Result<()> {
    // SAFETY: the caller is on the right thread.
    unsafe {
        let pattern: IUIAutomationLegacyIAccessiblePattern =
            pattern(element, UIA_LegacyIAccessiblePatternId)?;
        // Without one, asking for it does nothing and reports success.
        if pattern.CurrentDefaultAction()?.is_empty() {
            return Err(impossible());
        }
        pattern.DoDefaultAction()
    }
}

/// Scrolls the control, or the nearest one around it that can.
///
/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn scroll(
    element: &IUIAutomationElement,
    right: i32,
    down: i32,
) -> windows::core::Result<()> {
    const MOST_PARENTS: usize = 20;
    let amount = |steps: i32| match steps {
        0 => ScrollAmount_NoAmount,
        1.. => ScrollAmount_SmallIncrement,
        _ => ScrollAmount_SmallDecrement,
    };
    // SAFETY: the caller is on the right thread.
    unsafe {
        let automation = connect()?;
        let walker = automation.ControlViewWalker()?;
        let mut element = element.clone();
        for _ in 0..MOST_PARENTS {
            if let Ok(pattern) =
                pattern::<IUIAutomationScrollPattern>(&element, UIA_ScrollPatternId)
                && (down == 0 || pattern.CurrentVerticallyScrollable()?.as_bool())
                && (right == 0 || pattern.CurrentHorizontallyScrollable()?.as_bool())
            {
                // One step of the wheel is three lines.
                for _ in 0..right.abs().max(down.abs()) * 3 {
                    pattern.Scroll(amount(right), amount(down))?;
                }
                return Ok(());
            }
            element = walker.GetParentElement(&element)?;
        }
        Err(impossible())
    }
}

/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn pattern<T: Interface>(
    element: &IUIAutomationElement,
    id: UIA_PATTERN_ID,
) -> windows::core::Result<T> {
    // SAFETY: the caller is on the right thread.
    unsafe { element.GetCurrentPatternAs(id) }
}

fn impossible() -> windows::core::Error {
    windows::core::Error::from_hresult(windows::Win32::Foundation::E_NOTIMPL)
}

fn has_value(kind: UIA_CONTROLTYPE_ID) -> bool {
    [
        UIA_EditControlTypeId,
        UIA_ComboBoxControlTypeId,
        UIA_SpinnerControlTypeId,
        UIA_SliderControlTypeId,
    ]
    .contains(&kind)
}

/// The name a model sees, and whether the control reacts to the user.
fn role(kind: UIA_CONTROLTYPE_ID) -> (&'static str, bool) {
    [
        (UIA_ButtonControlTypeId, "button", true),
        (UIA_SplitButtonControlTypeId, "button", true),
        (UIA_CheckBoxControlTypeId, "checkbox", true),
        (UIA_RadioButtonControlTypeId, "radio button", true),
        (UIA_ComboBoxControlTypeId, "combo box", true),
        (UIA_EditControlTypeId, "text field", true),
        (UIA_HyperlinkControlTypeId, "link", true),
        (UIA_ListItemControlTypeId, "list item", true),
        (UIA_DataItemControlTypeId, "row", true),
        (UIA_TreeItemControlTypeId, "tree item", true),
        (UIA_MenuItemControlTypeId, "menu item", true),
        (UIA_TabItemControlTypeId, "tab", true),
        (UIA_SliderControlTypeId, "slider", true),
        (UIA_SpinnerControlTypeId, "spinner", true),
        (UIA_DocumentControlTypeId, "document", true),
        (UIA_TextControlTypeId, "text", false),
        (UIA_ImageControlTypeId, "image", false),
        (UIA_HeaderItemControlTypeId, "column header", true),
        (UIA_ProgressBarControlTypeId, "progress bar", false),
        (UIA_StatusBarControlTypeId, "status bar", false),
        (UIA_WindowControlTypeId, "window", false),
    ]
    .into_iter()
    .find(|(known, ..)| *known == kind)
    .map_or(("group", false), |(_, name, interactive)| {
        (name, interactive)
    })
}
