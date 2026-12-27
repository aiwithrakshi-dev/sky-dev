//! Reads the controls of a window through UI Automation.

use std::time::{Duration, Instant};

use sky_platform::{
    Accessibility, ElementIds, Found, PlatformError, Rect, Result, Whose, WindowContents,
    is_password_manager,
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY},
            Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::VARIANT,
        },
        UI::{Accessibility::*, WindowsAndMessaging::GetForegroundWindow},
    },
    core::BSTR,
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

pub struct WindowReader {
    worker: Worker<Reader>,
}

#[derive(Default)]
struct Reader {
    automation: Option<IUIAutomation2>,
    /// Windows identifies a control by a list of numbers.
    ids: ElementIds<Vec<i32>>,
}

impl WindowReader {
    pub fn start() -> Self {
        Self {
            worker: Worker::start(ACTION),
        }
    }
}

impl Accessibility for WindowReader {
    fn front_window(&self, whose: Whose, token_budget: usize) -> Result<WindowContents> {
        self.worker.run(TIME_LIMIT * 3, move |reader| {
            reader.read(whose, token_budget)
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
    fn read(&mut self, whose: Whose, token_budget: usize) -> Result<WindowContents> {
        // SAFETY: takes no arguments.
        let mut window = unsafe { GetForegroundWindow() };
        if whose == Whose::OtherApps && open_windows::is_ours(window) {
            window = open_windows::shown()?
                .into_iter()
                .find(|window| !open_windows::is_ours(*window) && !title(*window).is_empty())
                .ok_or(PlatformError::NoWindow)?;
        }
        if window.is_invalid() {
            return Err(PlatformError::NoWindow);
        }
        let app = process::name(process::id_of(window)).unwrap_or_default();
        if is_password_manager(&app) {
            return Ok(WindowContents::withheld(app));
        }
        let automation = match &self.automation {
            Some(automation) => automation,
            None => self.automation.insert(connect().map_err(failed(ACTION))?),
        };
        let found = controls(automation, window).map_err(failed(ACTION))?;
        let (elements, truncated) = self.ids.snapshot(found, token_budget);
        Ok(WindowContents {
            app,
            title: title(window),
            elements,
            truncated,
        })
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

fn controls(
    automation: &IUIAutomation2,
    window: HWND,
) -> windows::core::Result<Vec<Found<Vec<i32>>>> {
    // Fetching everything in one call matters: each call to another app takes
    // around a millisecond.
    //
    // SAFETY: every object comes from UI Automation and is used on its thread.
    let list = unsafe {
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

/// # Safety
///
/// Must run on the thread that fetched the element.
unsafe fn control(element: &IUIAutomationElement) -> windows::core::Result<Found<Vec<i32>>> {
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
            key: runtime_id(element)?,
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
