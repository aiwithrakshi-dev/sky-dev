//! Reads the controls of a window through UI Automation.

use std::{
    hash::{Hash, Hasher},
    thread,
    time::{Duration, Instant},
};

use sky_platform::{
    Accessibility, Element, ElementIds, Found, Gesture, PlatformError, Rect, Result, Which,
    WindowContents, is_password_manager,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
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
    /// Every control, up to about this many model tokens.
    Controls(usize),
    /// Only the control that has the keyboard. One question to the app
    /// instead of one about everything in its window.
    Focus,
}

/// A control in another app.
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
    fn read(&self, which: Which, token_budget: usize) -> Result<WindowContents> {
        self.worker.run(TIME_LIMIT * 3, move |reader| {
            reader.read(which, Extent::Controls(token_budget))
        })
    }

    fn read_focus(&self, which: Which) -> Result<WindowContents> {
        self.worker.run(TIME_LIMIT * 2, move |reader| {
            reader.read(which, Extent::Focus)
        })
    }

    fn check(&self, control: u32) -> Result<Element> {
        self.worker
            .run(TIME_LIMIT * 2, move |reader| reader.check(control))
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
        let element = self.control(id)?.element.clone();
        let automation = self.automation()?;
        // SAFETY: used on the thread that fetched it.
        let found = unsafe {
            cache_request(automation)
                .and_then(|request| control(&element.BuildUpdatedCache(&request)?))
        };
        // Whatever the reason, it cannot be used like this.
        found
            .map(|found| found.into_element(id).1)
            .map_err(|_| PlatformError::ControlGone)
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
            Which::BehindOurs if process::id_of(front) == std::process::id() => {
                *open_windows::of_others()?
                    .first()
                    .ok_or(PlatformError::NoWindow)?
            }
            Which::InFront | Which::BehindOurs => front,
        };
        if window.is_invalid() {
            return Err(PlatformError::NoWindow);
        }
        let app = process::name(process::id_of(window)).unwrap_or_default();
        if is_password_manager(&app) {
            return Ok(Ok(WindowContents::withheld(open_windows::id(window), app)));
        }
        let automation = self.automation()?;
        let (found, token_budget) = match extent {
            Extent::Controls(token_budget) => match controls(automation, window) {
                Ok(found) => (found, token_budget),
                Err(error) if error.code() == CHANGED => return Ok(Err(error)),
                Err(error) => return Err(failed(ACTION)(error)),
            },
            // The keyboard is in the window in front, and nowhere else.
            Extent::Focus if window == front => (focused(automation), usize::MAX),
            Extent::Focus => (Vec::new(), usize::MAX),
        };
        let (elements, truncated) = self.ids.snapshot(found, token_budget);
        Ok(Ok(WindowContents {
            window: open_windows::id(window),
            app,
            title: title(window),
            elements,
            truncated,
        }))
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
        ] {
            request.AddProperty(property)?;
        }
        Ok(request)
    }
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
        .collect())
}

/// The control that has the keyboard. Empty if the app does not say, which
/// the safety gate treats as not knowing.
fn focused(automation: &IUIAutomation2) -> Vec<Found<Control>> {
    // SAFETY: every object comes from UI Automation and is used on its thread.
    let found = unsafe {
        cache_request(automation)
            .and_then(|request| automation.GetFocusedElementBuildCache(&request))
            .and_then(|element| control(&element))
    };
    match found {
        Ok(found) => vec![found],
        Err(error) => {
            tracing::debug!(%error, "could not tell what has the keyboard");
            Vec::new()
        }
    }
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
            bounds: Rect::new(
                bounds.left.into(),
                bounds.top.into(),
                (bounds.right - bounds.left).into(),
                (bounds.bottom - bounds.top).into(),
            ),
            enabled: element.CachedIsEnabled()?.as_bool(),
            focused: element.CachedHasKeyboardFocus()?.as_bool(),
            secure,
        })
    }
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
