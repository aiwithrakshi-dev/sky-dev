//! Finds windows and tells what they belong to.

use std::{
    mem,
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use sky_platform::{
    Layer, MARKS_TITLE, OVERLAY_TITLE, PANEL_TITLE, Part, Point, Rect, Result, Scene, Stage,
    WindowId, is_hidden_by_names, is_password_manager, sees_one_app,
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_INVALID_WINDOW_HANDLE, HWND, LPARAM, NO_ERROR, POINT, RECT, SetLastError,
        },
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        },
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::WindowsAndMessaging::{
            EnumWindows, FindWindowExW, GA_ROOT, GA_ROOTOWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor,
            GetClassNameW, GetLayeredWindowAttributes, GetShellWindow, GetWindowLongW,
            GetWindowRect, InternalGetWindowText, IsIconic, IsWindowVisible,
            LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, LWA_COLORKEY, WINDOW_EX_STYLE,
            WINDOW_STYLE, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WindowFromPoint,
        },
    },
    core::{BOOL, PCWSTR, s, w},
};

use crate::{failed, last_front, process};

/// The taskbar on the main display and on the others.
const TASKBARS: [&str; 2] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
/// Show small pictures of other windows: Alt+Tab, the overview of all windows and
/// the taskbar, on Windows 11 and 10. Some of them are as large as the display,
/// with nothing in most of it.
const PREVIEWS: [&str; 3] = [
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskListThumbnailWnd",
];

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

/// The desktop with its icons is a window as well.
pub fn desktop() -> HWND {
    // SAFETY: takes no arguments.
    unsafe { GetShellWindow() }
}

/// Windows sometimes puts another window behind the icons.
pub fn is_desktop(window: HWND) -> bool {
    window == desktop() || class(window) == "WorkerW"
}

/// The program that a window is of. One program shows the windows of many of
/// Windows' own modern apps, and only what is in them belongs to the app.
pub fn app(window: HWND) -> String {
    const HOST: &str = "ApplicationFrameHost";
    let name = process::name(process::id_of(window)).unwrap_or_default();
    if !name.eq_ignore_ascii_case(HOST) {
        return name;
    }
    let kind = w!("Windows.UI.Core.CoreWindow");
    // SAFETY: the text outlives the call, and an invalid window has nothing in
    // it. While the app sleeps, there is none.
    unsafe { FindWindowExW(Some(window), None, kind, PCWSTR::null()) }
        .and_then(|inside| process::name(process::id_of(inside)))
        .unwrap_or(name)
}

/// Whether a window must not be seen, read or used.
pub fn is_hidden(window: HWND) -> bool {
    if !PREVIEWS.contains(&&*class(window)) {
        return is_of_a_hidden_app(window);
    }
    // It tells what is in the others, also in those that are covered or small.
    let others = shown().unwrap_or_default();
    sees_one_app() || others.into_iter().any(is_of_a_hidden_app)
}

/// Another program may show a dialog for an app, such as the one for printing.
fn is_of_a_hidden_app(window: HWND) -> bool {
    let program = app(window);
    // SAFETY: an invalid window gives an invalid result.
    let owner = unsafe { GetAncestor(window, GA_ROOTOWNER) };
    if owner.is_invalid() || owner == window {
        is_hidden_by_names(&[&program])
    } else {
        is_hidden_by_names(&[&program, &app(owner)])
    }
}

/// Whether a window lies over those of every ordinary program, also over the
/// ones that always stay on top. Windows does that with the Start menu, its
/// search and the quick settings, and has no documented way to ask. Without an
/// answer, the name of the program tells.
pub fn is_over_everything(window: HWND) -> bool {
    type GetWindowBand = unsafe extern "system" fn(HWND, *mut u32) -> BOOL;
    const ORDINARY: u32 = 1;
    static ASK: OnceLock<Option<GetWindowBand>> = OnceLock::new();

    let ask = ASK.get_or_init(|| {
        // SAFETY: both texts end in zero, and every program with windows has this
        // library. The function takes a window and writes one number.
        unsafe {
            let library = GetModuleHandleW(w!("user32.dll")).ok()?;
            let function = GetProcAddress(library, s!("GetWindowBand"))?;
            Some(mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GetWindowBand,
            >(function))
        }
    });
    let mut band = 0;
    // SAFETY: `band` outlives the call, and an invalid window makes it fail.
    if ask.is_some_and(|ask| unsafe { ask(window, &raw mut band) }.as_bool()) {
        return band > ORDINARY;
    }
    [
        "searchhost",
        "searchapp",
        "shellexperiencehost",
        "shellhost",
        "startmenuexperiencehost",
    ]
    .contains(&app(window).to_lowercase().as_str())
}

/// Whether a window is one that people work in. Some programs keep others above
/// everything, to show or to catch something. Nobody can use the keyboard
/// there, and many of them cannot even be seen.
pub fn is_for_people(window: HWND) -> bool {
    let style = ex_style(window);
    ![WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT]
        .into_iter()
        .any(|kind| style.contains(kind))
}

/// The window behind Sky-Dev's own: the one that the user worked in before
/// they used ours, or the desktop.
pub fn behind_ours() -> Result<HWND> {
    // SAFETY: takes no pointers.
    let is_small = |window: HWND| unsafe { IsIconic(window) }.as_bool();
    let last = last_front::get()
        .filter(|window| is_desktop(*window) || is_shown(*window) && !is_small(*window));
    if let Some(last) = last {
        return Ok(last);
    }
    // Windows did not tell. One that always stays on top says nothing about
    // where the user is, so it comes last.
    let mut others = of_others()?;
    others.retain(|window| is_for_people(*window) && !is_small(*window));
    others.sort_by_key(|window| ex_style(*window).contains(WS_EX_TOPMOST));
    Ok(others.first().copied().unwrap_or_else(desktop))
}

/// Where a window is, unless it says that it fills its display.
pub fn area(window: HWND) -> Option<Rect> {
    let mut area = RECT::default();
    let mut display = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: both outlive the calls, and `display` says how large it is.
    unsafe {
        GetWindowRect(window, &raw mut area).ok()?;
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &raw mut display).ok().ok()?;
    }
    let size = |area: RECT| (area.right - area.left, area.bottom - area.top);
    let ((width, height), room) = (size(area), size(display.rcWork));
    (width < room.0 || height < room.1).then(|| rect(area))
}

/// Whether the first window below those that always stay on top is one of
/// Sky-Dev's own.
pub fn ours_is_next() -> Result<bool> {
    let next = shown()?.into_iter().find(|window| {
        // SAFETY: takes no pointers.
        let is_small = unsafe { IsIconic(*window) }.as_bool();
        !is_small
            && is_for_people(*window)
            && !ex_style(*window).contains(WS_EX_TOPMOST)
            && !title(*window).is_empty()
    });
    Ok(next.is_some_and(is_ours))
}

fn ex_style(window: HWND) -> WINDOW_EX_STYLE {
    // SAFETY: takes no pointers. An invalid window has no style.
    WINDOW_EX_STYLE(unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32)
}

/// What kind of window it is, by the name that its program gave that kind.
fn class(window: HWND) -> String {
    let mut text = [0; 64];
    // SAFETY: Windows is told the size of `text` and writes no further.
    let length = unsafe { GetClassNameW(window, &mut text) };
    String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
}

/// The user's windows, front to back.
pub fn of_others() -> Result<Vec<HWND>> {
    let desktop = desktop();
    Ok(shown()?
        .into_iter()
        .filter(|window| {
            process::id_of(*window) != std::process::id()
                && *window != desktop
                && !title(*window).is_empty()
                && !is_hidden(*window)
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
        style.contains(WS_POPUP)
            && !style.contains(WS_CAPTION)
            // It belongs to the same program as the windows of folders.
            && !TASKBARS.contains(&&*class(window))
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

/// What a picture of a display may show now.
pub fn scene(display: Rect) -> Result<Scene> {
    static STAGE: Mutex<Stage> = Mutex::new(Stage::new());

    let mut layers = layers()?;
    let wait = STAGE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .look(&mut layers, Instant::now());
    // The desktop itself is a window, but there may be a gap.
    let ground = if sees_one_app() {
        Part::Black
    } else {
        Part::Screen
    };
    let mut scene = Scene::new(display, ground, &layers);
    scene.wait = scene.wait.max(wait);
    Ok(scene)
}

/// Every window on the screen, from back to front.
fn layers() -> Result<Vec<Layer>> {
    let is_private = sees_one_app();
    let ordinary = shown()?;
    let mut above = above_programs();
    above.retain(|window| !ordinary.contains(window));
    let all = above
        .iter()
        .map(|window| (*window, true))
        .chain(ordinary.iter().map(|window| (*window, false)));
    let layers = all.rev().filter_map(|(window, is_above)| {
        let kind = class(window);
        let is_taskbar = TASKBARS.contains(&&*kind);
        let is_shell = is_taskbar || is_desktop(window);
        let is_overlay = is_above || PREVIEWS.contains(&&*kind);
        let is_used = is_for_people(window);
        // These are in no picture, which shows what is behind them.
        let is_drawing = process::id_of(window) == std::process::id()
            && [OVERLAY_TITLE, PANEL_TITLE, MARKS_TITLE].contains(&&*title(window));
        // Some programs keep an empty window over the whole display.
        let is_empty = !is_shell && !is_overlay && !is_used && area(window).is_none();
        if is_drawing || is_empty {
            return None;
        }
        // The desktop and the taskbar belong to File Explorer, and show more
        // than its folders.
        let may_be_seen = if is_private {
            !is_shell && !is_hidden(window)
        } else {
            is_taskbar || !is_hidden(window)
        };
        Some(Layer {
            window: id(window).0,
            area: seen_area(window)?,
            may_be_seen,
            is_for_people: is_shell || is_used && !is_overlay,
            is_solid: !is_overlay && is_solid(window, is_used),
            fades_for: Duration::ZERO,
        })
    });
    Ok(layers.collect())
}

/// What Windows shows above every program, front to back: messages that come in,
/// the Start menu and the like. [`shown`] cannot have them, because Windows
/// leaves them out of its list.
fn above_programs() -> Vec<HWND> {
    const TRIES: usize = 5;
    let kinds = [
        w!("Windows.UI.Core.CoreWindow"),
        w!("ControlCenterWindow"),
        w!("XamlExplorerHostIslandWindow"),
    ];
    let mut found = Vec::new();
    for kind in kinds {
        for _ in 0..TRIES {
            let (windows, is_all) = every(kind);
            if is_all {
                found.extend(windows);
                break;
            }
        }
    }
    found.retain(|window| is_shown(*window));
    found
}

/// The windows of one kind, and whether that is all of them.
fn every(kind: PCWSTR) -> (Vec<HWND>, bool) {
    let mut windows: Vec<HWND> = Vec::new();
    loop {
        // SAFETY: `kind` is a text that is always there. A window that has
        // closed makes it fail.
        let next = unsafe {
            SetLastError(NO_ERROR);
            FindWindowExW(None, windows.last().copied(), kind, PCWSTR::null())
        };
        match next {
            Ok(window) => windows.push(window),
            // The last one has closed meanwhile, so nobody knows what comes next.
            Err(error) => {
                let is_all = error.code() != ERROR_INVALID_WINDOW_HANDLE.to_hresult();
                return (windows, is_all);
            }
        }
    }
}

/// Whether nothing behind a window shines through it. Those that Windows shows
/// above every program can be much larger than what is in them.
fn is_solid(window: HWND, is_for_people: bool) -> bool {
    if is_over_everything(window) {
        return false;
    }
    let style = ex_style(window);
    // Browsers and others draw all their windows like this. If people work in
    // one it is solid, and if it is a small one nobody can tell. The window of
    // the Terminal can be see-through, and does not say so.
    let may_be_clear = style.contains(WS_EX_NOREDIRECTIONBITMAP)
        && (!is_for_people || class(window) == "CASCADIA_HOSTING_WINDOW_CLASS");
    if may_be_clear || style.contains(WS_EX_TRANSPARENT) {
        return false;
    }
    if !style.contains(WS_EX_LAYERED) {
        return true;
    }
    let (mut alpha, mut how) = (0, LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
    // SAFETY: both outlive the call. It fails for a window that decides for each
    // pixel.
    let told = unsafe {
        GetLayeredWindowAttributes(window, None, Some(&raw mut alpha), Some(&raw mut how))
    };
    told.is_ok() && !how.contains(LWA_COLORKEY) && (!how.contains(LWA_ALPHA) || alpha == u8::MAX)
}

/// Every app that has a window open, for the user to choose from.
pub fn apps() -> Result<Vec<String>> {
    let mut apps: Vec<_> = shown()?
        .into_iter()
        .filter(|window| {
            process::id_of(*window) != std::process::id()
                && !is_desktop(*window)
                && !title(*window).is_empty()
                && is_for_people(*window)
        })
        .map(app)
        .filter(|app| !app.is_empty() && !is_password_manager(app))
        .collect();
    apps.sort_unstable();
    apps.dedup();
    Ok(apps)
}

/// Without the edges that nobody sees, through which the window behind shows.
fn seen_area(window: HWND) -> Option<Rect> {
    let mut area = RECT::default();
    // SAFETY: the size passed is the size of `area`, which outlives the call.
    let asked = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut area).cast(),
            size_of::<RECT>() as u32,
        )
    };
    if asked.is_err() {
        // SAFETY: as above.
        unsafe { GetWindowRect(window, &raw mut area) }.ok()?;
    }
    Some(rect(area))
}

fn rect(area: RECT) -> Rect {
    Rect::new(
        area.left.into(),
        area.top.into(),
        (area.right - area.left).into(),
        (area.bottom - area.top).into(),
    )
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
