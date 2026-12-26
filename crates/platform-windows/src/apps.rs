//! Starts apps, and lists and raises their windows.

use std::{
    thread,
    time::{Duration, Instant},
};

use sky_platform::{
    Apps, MARKS_TITLE, OVERLAY_TITLE, OpenWindow, PlatformError, Point, Rect, Result, WindowId,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
            Threading::GetCurrentThreadId,
        },
        UI::{
            Shell::{
                BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem,
                IVirtualDesktopManager, KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN,
                SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteW,
                VirtualDesktopManager,
            },
            WindowsAndMessaging::{
                CallNextHookEx, GA_ROOT, GUITHREADINFO, GetAncestor, GetForegroundWindow,
                GetGUIThreadInfo, GetWindowThreadProcessId, HCBT_ACTIVATE, HHOOK, HWND_TOPMOST,
                IsIconic, SW_RESTORE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_ASYNCWINDOWPOS,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SetForegroundWindow,
                SetWindowPos, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, WH_CBT,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use crate::{failed, input, open_windows, process, worker::Worker};

const OPENING: &str = "Opening the app";
const RAISING: &str = "Switching the window";
const OPEN_TIMEOUT: Duration = Duration::from_secs(15);
const RAISE_TIMEOUT: Duration = Duration::from_millis(1500);
/// How long one try may take before the next.
const RAISE_AGAIN: Duration = Duration::from_millis(50);
/// A window that does not answer holds a step up no longer than this.
const SETTLE_TIMEOUT: Duration = Duration::from_millis(100);
const LOOK_AGAIN: Duration = Duration::from_millis(2);
/// How long there may be no window in front while one comes after another.
const BETWEEN_WINDOWS: Duration = Duration::from_millis(200);
const FINDING_THE_DESKTOP: Duration = Duration::from_millis(500);

pub struct SystemApps {
    /// The Start menu and the virtual desktops need COM.
    worker: Worker<()>,
}

impl SystemApps {
    pub fn start() -> Self {
        Self {
            worker: Worker::start(OPENING),
        }
    }
}

impl Apps for SystemApps {
    fn windows(&self) -> Result<Vec<OpenWindow>> {
        Ok(open_windows::of_others()?
            .into_iter()
            .map(describe)
            .collect())
    }

    fn ours_in_front(&self) -> Result<bool> {
        Ok(process::id_of(front()) == std::process::id())
    }

    fn front(&self) -> Result<Option<OpenWindow>> {
        let window = front();
        let theirs = !window.is_invalid() && process::id_of(window) != std::process::id();
        let window = if open_windows::is_desktop(window) {
            open_windows::desktop()
        } else {
            window
        };
        Ok(theirs.then(|| describe(window)))
    }

    fn behind_ours(&self) -> Result<Option<OpenWindow>> {
        open_windows::behind_ours().map(|window| Some(describe(window)))
    }

    fn ours_at(&self, point: Point) -> Result<Option<bool>> {
        // The overlay lies over everything and lets clicks through. Should
        // Windows name it all the same, that says nothing about what is below.
        Ok(open_windows::at(point)
            .filter(|(_, window)| open_windows::title(*window) != OVERLAY_TITLE)
            .map(|(_, window)| process::id_of(window) == std::process::id()))
    }

    fn lift_drawings(&self) -> Result<()> {
        // From back to front, because each one ends up above all the others.
        for window in open_windows::shown()?.into_iter().rev() {
            let ours = process::id_of(window) == std::process::id();
            if !ours || ![OVERLAY_TITLE, MARKS_TITLE].contains(&&*open_windows::title(window)) {
                continue;
            }
            // SAFETY: takes no pointers, and an invalid window makes it fail.
            unsafe {
                SetWindowPos(
                    window,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    // The card owns these windows, and stays where it is.
                    SWP_ASYNCWINDOWPOS
                        | SWP_NOACTIVATE
                        | SWP_NOMOVE
                        | SWP_NOOWNERZORDER
                        | SWP_NOSIZE,
                )
            }
            .map_err(failed("Drawing on the screen"))?;
        }
        Ok(())
    }

    fn open_apps(&self) -> Result<Vec<String>> {
        open_windows::apps()
    }

    fn is_on_another_desktop(&self, window: WindowId) -> Result<bool> {
        self.worker.run(FINDING_THE_DESKTOP, move |()| {
            // SAFETY: COM is running on this thread.
            let desktops: IVirtualDesktopManager =
                unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }
                    .map_err(failed("Finding the desktop of a window"))?;
            let window = open_windows::handle(window);
            // SAFETY: takes no pointers. Of a window that was closed or hidden,
            // Windows does not know a desktop, and gives an error.
            let is_here = unsafe { desktops.IsWindowOnCurrentVirtualDesktop(window) };
            Ok(is_here.is_ok_and(|is_here| !is_here.as_bool()))
        })
    }

    fn ours_is_next(&self) -> Result<bool> {
        open_windows::ours_is_next()
    }

    fn front_hides_drawings(&self) -> Result<bool> {
        Ok(open_windows::is_over_everything(front()))
    }

    fn front_area(&self) -> Result<Option<Rect>> {
        Ok(open_windows::area(front()))
    }

    fn without_the_keyboard(&self, show: &mut dyn FnMut()) {
        let stays = Stays::begin()
            .inspect_err(|error| tracing::warn!(%error, "a window may take the keyboard"));
        show();
        drop(stays);
    }

    fn may_take_the_keyboard(&self) -> Result<()> {
        input::nudge()
    }

    fn leave_ours(&self) -> Result<()> {
        if nobody_is_in_front() || self.ours_in_front()? {
            self.bring_to_front(open_windows::id(open_windows::behind_ours()?))?;
        }
        Ok(())
    }

    fn bring_to_front(&self, window: WindowId) -> Result<()> {
        let window = open_windows::handle(window);
        // SAFETY: an invalid window makes these fail.
        let restored = unsafe {
            let small = IsIconic(window).as_bool();
            if small {
                // Returns whether it was visible before, which does not matter.
                let _ = ShowWindow(window, SW_RESTORE);
            }
            small
        };
        // Windows may put another window behind the icons of the desktop.
        let is_there = || {
            let front = front();
            front == window || open_windows::is_desktop(window) && open_windows::is_desktop(front)
        };
        if is_there() && !restored {
            return Ok(());
        }
        let start = Instant::now();
        while !is_there() {
            if start.elapsed() > RAISE_TIMEOUT {
                return Err(PlatformError::system(RAISING, "Windows did not allow it"));
            }
            // Windows only lets the program that sent the latest input do
            // this. An event that does nothing is enough.
            input::nudge()?;
            // SAFETY: as above. Success is checked by the loops.
            if !unsafe { SetForegroundWindow(window) }.as_bool() {
                tracing::debug!("Windows kept the other window in front");
            }
            // It is usually in front at once.
            let asked = Instant::now();
            while !is_there() && asked.elapsed() < RAISE_AGAIN {
                thread::sleep(LOOK_AGAIN);
            }
        }
        settle(window);
        Ok(())
    }

    fn open(&self, name: &str, quietly: bool) -> Result<()> {
        let name = name.to_owned();
        self.worker.run(OPEN_TIMEOUT, move |()| {
            let installed = installed().map_err(failed(OPENING))?;
            let app = best_match(&name, installed.iter().map(|(label, _)| label.as_str()))
                .and_then(|index| installed.get(index))
                .ok_or(PlatformError::NoSuchApp(name))?;
            let show = if quietly {
                SW_SHOWNOACTIVATE
            } else {
                SW_SHOWNORMAL
            };
            let target = HSTRING::from(format!("shell:AppsFolder\\{}", app.1));
            // SAFETY: the texts outlive the call. The target comes from the
            // Start menu, so this can only start installed apps.
            let result = unsafe {
                ShellExecuteW(
                    None,
                    PCWSTR::null(),
                    &target,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    show,
                )
            };
            // Numbers up to 32 are errors, for reasons of history.
            if result.0 as usize > 32 {
                Ok(())
            } else {
                Err(PlatformError::system(
                    OPENING,
                    format!("Windows gave error {}", result.0 as usize),
                ))
            }
        })
    }
}

/// While this exists, no window of this thread can come to the front. A program
/// whose hot key was just pressed has the right to do that, and showing a window
/// uses it.
struct Stays(HHOOK);

impl Stays {
    fn begin() -> windows::core::Result<Self> {
        unsafe extern "system" fn refuse(code: i32, what: WPARAM, more: LPARAM) -> LRESULT {
            if u32::try_from(code) == Ok(HCBT_ACTIVATE) {
                return LRESULT(1);
            }
            // SAFETY: passes on what Windows gave us.
            unsafe { CallNextHookEx(None, code, what, more) }
        }
        // SAFETY: `refuse` has the right signature and lives as long as the
        // program. It is only for this thread.
        unsafe { SetWindowsHookExW(WH_CBT, Some(refuse), None, GetCurrentThreadId()) }.map(Self)
    }
}

impl Drop for Stays {
    fn drop(&mut self) {
        // SAFETY: this type is the only owner of the hook.
        if let Err(error) = unsafe { UnhookWindowsHookEx(self.0) } {
            tracing::error!(%error, "Sky-Dev's windows can no longer take the keyboard");
        }
    }
}

fn describe(window: HWND) -> OpenWindow {
    OpenWindow {
        id: open_windows::id(window),
        app: open_windows::app(window),
        title: open_windows::title(window),
    }
}

/// Whether Windows has left no window in front, so that whatever is typed is
/// lost.
fn nobody_is_in_front() -> bool {
    let start = Instant::now();
    while front().is_invalid() {
        if start.elapsed() >= BETWEEN_WINDOWS {
            return true;
        }
        thread::sleep(LOOK_AGAIN);
    }
    false
}

fn front() -> HWND {
    // SAFETY: an invalid window gives an invalid result.
    unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) }
}

/// Waits until a window that came to the front has heard so. Only then has it
/// given the keyboard to one of its controls: before that, keys would go
/// nowhere, and nobody could say what they would be typed into.
fn settle(window: HWND) {
    // SAFETY: takes no pointers. An invalid window has no thread.
    let owner = unsafe { GetWindowThreadProcessId(window, None) };
    if owner == 0 {
        return;
    }
    let start = Instant::now();
    while start.elapsed() < SETTLE_TIMEOUT {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..GUITHREADINFO::default()
        };
        // SAFETY: `info` says how large it is, and outlives the call.
        let asked = unsafe { GetGUIThreadInfo(owner, &raw mut info) };
        // A program that does not say is not worth waiting for.
        if asked.is_err() || info.hwndActive == window {
            return;
        }
        thread::sleep(LOOK_AGAIN);
    }
    // A dialog of that window may have the keyboard instead.
    tracing::debug!("the window in front did not take the keyboard itself");
}

/// Everything in the Start menu, as the name shown and the name to start it by.
fn installed() -> windows::core::Result<Vec<(String, String)>> {
    let mut apps = Vec::new();
    // SAFETY: COM is running on this thread, and every object stays on it.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut item = [None];
            let mut fetched = 0;
            items.Next(&mut item, Some(&raw mut fetched))?;
            let [Some(item)] = item else { break };
            // An entry without both names cannot be started.
            if let (Ok(label), Ok(target)) = (
                name(&item, SIGDN_NORMALDISPLAY),
                name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) {
                apps.push((label, target));
            }
        }
    }
    Ok(apps)
}

/// # Safety
///
/// Must run on the thread that fetched the item.
unsafe fn name(item: &IShellItem, kind: SIGDN) -> windows::core::Result<String> {
    // SAFETY: Windows gives a text that ends in zero and is ours to free.
    unsafe {
        let text: PWSTR = item.GetDisplayName(kind)?;
        let name = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        Ok(name)
    }
}

/// The app with this name, or else the shortest name that contains it as whole
/// words: "Edge" means "Microsoft Edge", and not "Edge Settings Helper".
fn best_match<'a>(wanted: &str, names: impl Iterator<Item = &'a str>) -> Option<usize> {
    let words = |text: &str| {
        text.to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let wanted = words(wanted);
    if wanted.is_empty() {
        return None;
    }
    names
        .map(words)
        .enumerate()
        .filter(|(_, name)| name.windows(wanted.len()).any(|part| part == wanted))
        .min_by_key(|(_, name)| (*name != wanted, name.len()))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::best_match;

    #[test]
    fn apps_are_found_by_the_name_people_use() {
        let names = [
            "Edge Settings Helper",
            "Microsoft Edge",
            "Notepad++",
            "Notepad",
            "Visual Studio Code",
        ];
        for (wanted, expected) in [
            ("notepad", Some(2)),
            ("Notepad", Some(2)),
            ("edge", Some(1)),
            ("Visual Studio", Some(4)),
            ("Note", None),
            ("  ", None),
            ("Photoshop", None),
        ] {
            assert_eq!(best_match(wanted, names.into_iter()), expected, "{wanted}");
        }
    }
}
