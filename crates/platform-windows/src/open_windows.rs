//! Finds windows and tells what they belong to.

use sky_platform::{OVERLAY_TITLE, Point, Rect, Result, WindowId, is_password_manager};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        UI::WindowsAndMessaging::{
            EnumWindows, GA_ROOT, GWL_STYLE, GetAncestor, GetShellWindow, GetWindowLongW,
            GetWindowRect, InternalGetWindowText, IsWindowVisible, WINDOW_STYLE, WS_CAPTION,
            WS_POPUP, WindowFromPoint,
        },
    },
    core::BOOL,
};

use crate::{failed, process};

/// Whether a window, or the window around it, is one the user can use in
/// Sky-Dev. The overlay lets everything through, so it does not count.
pub fn is_ours(window: HWND) -> bool {
    // SAFETY: an invalid window gives an invalid result.
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    !root.is_invalid() && process::id_of(root) == std::process::id() && title(root) != OVERLAY_TITLE
}

/// What a click at a point would reach: the innermost window there, and the
/// one around it. Windows that let clicks through do not count.
pub fn at(point: Point) -> Option<(HWND, HWND)> {
    // SAFETY: neither takes a pointer, and an invalid window gives an invalid
    // result.
    unsafe {
        let inner = WindowFromPoint(pixel(point));
        let root = GetAncestor(inner, GA_ROOT);
        (!root.is_invalid()).then_some((inner, root))
    }
}

pub fn pixel(point: Point) -> POINT {
    POINT {
        x: point.x.round() as i32,
        y: point.y.round() as i32,
    }
}

/// Windows are numbered by their Windows handle.
pub fn id(window: HWND) -> WindowId {
    WindowId(window.0 as usize as u64)
}

pub fn handle(id: WindowId) -> HWND {
    HWND(id.0 as usize as *mut _)
}

/// The user's windows, front to back.
pub fn of_others() -> Result<Vec<HWND>> {
    // SAFETY: takes no arguments.
    let desktop = unsafe { GetShellWindow() };
    Ok(shown()?
        .into_iter()
        .filter(|window| {
            let process = process::id_of(*window);
            process != std::process::id()
                && *window != desktop
                && !title(*window).is_empty()
                && !process::name(process).is_ok_and(|name| is_password_manager(&name))
        })
        .collect())
}

/// Open menus, lists that have dropped down and the like, front to back.
/// Windows gives them windows of their own, in front of the one that they
/// belong to.
pub fn opened_by(window: HWND) -> Vec<HWND> {
    const MOST: usize = 4;
    let is_opened = |window: HWND| {
        // SAFETY: takes no pointers. An invalid window has no style.
        let style = WINDOW_STYLE(unsafe { GetWindowLongW(window, GWL_STYLE) } as u32);
        style.contains(WS_POPUP) && !style.contains(WS_CAPTION)
    };
    let process = process::id_of(window);
    shown()
        .unwrap_or_default()
        .into_iter()
        .take_while(|other| *other != window)
        .filter(|other| process::id_of(*other) == process && is_opened(*other))
        .take(MOST)
        .collect()
}

/// Where password managers are on the screen.
pub fn secret_areas() -> Result<Vec<Rect>> {
    Ok(shown()?
        .into_iter()
        .filter(|window| {
            process::name(process::id_of(*window)).is_ok_and(|name| is_password_manager(&name))
        })
        .filter_map(|window| {
            let mut area = RECT::default();
            // SAFETY: `area` outlives the call.
            unsafe { GetWindowRect(window, &raw mut area) }.ok()?;
            Some(Rect::new(
                area.left.into(),
                area.top.into(),
                (area.right - area.left).into(),
                (area.bottom - area.top).into(),
            ))
        })
        .collect())
}

/// Never waits. The usual function would ask one of our own windows with a
/// message, and wait for its thread to be free. The input hooks call this, and
/// Windows removes a hook that takes too long, without telling anyone.
pub fn title(window: HWND) -> String {
    let mut text = [0; 256];
    // SAFETY: Windows is told the size of `text` and writes no further.
    let length = unsafe { InternalGetWindowText(window, &mut text) };
    String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
}

/// Windows the user can see, front to back.
pub fn shown() -> Result<Vec<HWND>> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed below, borrowed for the whole
        // call and used by no one else.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        true.into()
    }

    let mut list = Vec::new();
    // SAFETY: `add` has the right signature and `list` outlives the call.
    unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) }
        .map_err(failed("Listing the windows"))?;
    list.retain(|window| is_shown(*window));
    Ok(list)
}

fn is_shown(window: HWND) -> bool {
    let mut cloaked = 0_u32;
    // SAFETY: the size passed is the size of `cloaked`. It stays zero if the
    // call fails.
    unsafe {
        if DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
        .is_err()
        {
            tracing::debug!("could not tell whether a window is hidden");
        }
        IsWindowVisible(window).as_bool() && cloaked == 0
    }
}
