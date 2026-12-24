//! Finds windows and tells what they belong to.

use sky_platform::{OVERLAY_TITLE, Rect, Result, WindowId, is_password_manager};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        UI::WindowsAndMessaging::{
            EnumWindows, GA_ROOT, GetAncestor, GetShellWindow, GetWindowRect, GetWindowTextW,
            IsWindowVisible,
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

pub fn title(window: HWND) -> String {
    let mut text = [0; 256];
    // SAFETY: Windows is told the size of `text` and writes no further.
    let length = unsafe { GetWindowTextW(window, &mut text) };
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
