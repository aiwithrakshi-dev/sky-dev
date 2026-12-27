//! Remembers which window the user worked in last. Once one of Sky-Dev's own
//! has the keyboard, Windows does not tell which one had it before: the first
//! in its list may be one that another program keeps above everything.

use std::{
    sync::{
        Once,
        atomic::{AtomicIsize, Ordering},
    },
    thread,
};

use windows::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        WindowsAndMessaging::{
            EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW, MSG, WINEVENT_OUTOFCONTEXT,
            WINEVENT_SKIPOWNPROCESS,
        },
    },
};

use crate::open_windows::{desktop, is_desktop, is_for_people, is_ours, title};

/// The window as a number. Zero if none has been seen yet.
static LAST: AtomicIsize = AtomicIsize::new(0);
static STARTED: Once = Once::new();

/// Begins to remember, for as long as the program runs.
pub fn start() {
    STARTED.call_once(|| {
        thread::spawn(listen);
    });
}

fn listen() {
    // SAFETY: the procedure has the right signature and lives as long as the
    // program.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_change),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_invalid() {
        tracing::warn!("cannot tell which window the user works in");
        return;
    }
    // SAFETY: takes no arguments.
    remember(unsafe { GetForegroundWindow() });
    let mut message = MSG::default();
    // Windows calls the procedure while this waits, and no message ever comes.
    // SAFETY: `message` outlives the call.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {}
}

unsafe extern "system" fn on_change(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    remember(window);
}

/// The taskbar, the Start menu and the like only lead from one window to the
/// next. They have no name, or are marked as tools.
fn remember(window: HWND) {
    if window.is_invalid() || is_ours(window) {
        return;
    }
    let window = if is_desktop(window) {
        desktop()
    } else if !title(window).is_empty() && is_for_people(window) {
        window
    } else {
        return;
    };
    LAST.store(window.0 as isize, Ordering::Relaxed);
}

pub fn get() -> Option<HWND> {
    let window = HWND(LAST.load(Ordering::Relaxed) as *mut _);
    (!window.is_invalid()).then_some(window)
}
