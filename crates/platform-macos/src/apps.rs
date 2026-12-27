//! Starts apps, and lists and raises their windows.

use std::{
    collections::{HashMap, HashSet},
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use dispatch2::run_on_main;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSRunningApplication, NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior,
    NSWorkspace,
};
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use objc2_core_graphics::{
    CGDisplayBounds, CGMainDisplayID, CGWindowID, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
};
use objc2_foundation::{NSPoint, NSString};
use sky_platform::{
    Apps, MARKS_TITLE, ORB_TITLE, OVERLAY_TITLE, OpenWindow, PANEL_TITLE, PlatformError, Point,
    Result, WindowId, is_hidden_by_names, is_password_manager,
};

use crate::ax::{self, KnownWindows, attribute, text};

const RAISE_TIMEOUT: Duration = Duration::from_millis(1500);
/// For an app that has none. The others are counted from one.
const NO_WINDOW: WindowId = WindowId(0);

pub struct SystemApps {
    pub known: Arc<KnownWindows>,
}

impl SystemApps {
    /// The window that an app has in use.
    fn window_of(&self, app: &NSRunningApplication) -> OpenWindow {
        let process = app.processIdentifier();
        let connection = connect(process);
        // Asked once. An app that is busy, or has no window, is still in
        // front.
        let window = attribute(&connection, "AXFocusedWindow")
            .or_else(|| attribute(&connection, "AXMainWindow"));
        let (id, title) = ax::element(window).map_or((NO_WINDOW, String::new()), |window| {
            let title = text(attribute(&window, "AXTitle"));
            (self.known.id_of(window, process), title)
        });
        OpenWindow {
            id,
            app: name(app),
            title,
        }
    }
}

impl Apps for SystemApps {
    fn windows(&self) -> Result<Vec<OpenWindow>> {
        let workspace = NSWorkspace::sharedWorkspace();
        // macOS does not tell the order of windows. The app that has the menu
        // bar comes first, which is the order that matters.
        let first = workspace.menuBarOwningApplication();
        let others = workspace.runningApplications();
        let mut apps: Vec<_> = first.into_iter().chain(others.iter()).collect();
        apps.retain(|app| {
            app.activationPolicy() == NSApplicationActivationPolicy::Regular
                && !is_ours(app)
                && !is_hidden(app)
        });

        let mut windows: Vec<OpenWindow> = Vec::new();
        for app in apps {
            let process = app.processIdentifier();
            for window in ax::elements(attribute(&connect(process), "AXWindows")) {
                let title = text(attribute(&window, "AXTitle"));
                let id = self.known.id_of(window, process);
                if !title.is_empty() && !windows.iter().any(|known| known.id == id) {
                    windows.push(OpenWindow {
                        id,
                        app: name(&app),
                        title,
                    });
                }
            }
        }
        Ok(windows)
    }

    fn ours_in_front(&self) -> Result<bool> {
        Ok(front().is_some_and(|app| is_ours(&app)))
    }

    fn front(&self) -> Result<Option<OpenWindow>> {
        Ok(spotlight()
            .or_else(front)
            .filter(|app| !is_ours(app))
            .map(|app| self.window_of(&app)))
    }

    fn behind_ours(&self) -> Result<Option<OpenWindow>> {
        // Sky-Dev has no menu bar of its own, so the bar still belongs to the
        // app behind it.
        Ok(NSWorkspace::sharedWorkspace()
            .menuBarOwningApplication()
            .filter(|app| !is_ours(app))
            .map(|app| self.window_of(&app)))
    }

    fn ours_at(&self, point: Point) -> Result<Option<bool>> {
        Ok(Some(who_is_at(point) == Some(Owner::Us)))
    }

    fn stay_when_hidden(&self) -> Result<()> {
        run_on_main(|mtm| {
            for window in NSApplication::sharedApplication(mtm).windows().iter() {
                let title = window.title().to_string();
                if [ORB_TITLE, PANEL_TITLE].contains(&title.as_str()) {
                    window.setCanHide(false);
                }
            }
        });
        Ok(())
    }

    fn lift_drawings(&self) -> Result<()> {
        run_on_main(|mtm| {
            for window in NSApplication::sharedApplication(mtm).windows().iter() {
                let title = window.title().to_string();
                if [OVERLAY_TITLE, MARKS_TITLE].contains(&title.as_str()) {
                    window.setCanHide(false);
                    // Above the Dock, the menu bar and open menus.
                    window.setLevel(NSScreenSaverWindowLevel);
                    // Also where another app fills the display.
                    window.setCollectionBehavior(
                        NSWindowCollectionBehavior::CanJoinAllSpaces
                            | NSWindowCollectionBehavior::CanJoinAllApplications
                            | NSWindowCollectionBehavior::FullScreenAuxiliary
                            | NSWindowCollectionBehavior::Stationary
                            | NSWindowCollectionBehavior::IgnoresCycle,
                    );
                }
            }
        });
        Ok(())
    }

    fn open_apps(&self) -> Result<Vec<String>> {
        let running = NSWorkspace::sharedWorkspace().runningApplications();
        let mut apps: Vec<_> = running
            .iter()
            .filter(|app| {
                app.activationPolicy() == NSApplicationActivationPolicy::Regular && !is_ours(app)
            })
            .map(|app| name(&app))
            .filter(|app| !app.is_empty() && !is_password_manager(app))
            .collect();
        apps.sort_unstable();
        apps.dedup();
        Ok(apps)
    }

    fn is_on_another_desktop(&self, window: WindowId) -> Result<bool> {
        // An app only lists its windows in the space that can be seen.
        Ok(self.known.find(window).is_some_and(|known| {
            let listed = ax::elements(attribute(&connect(known.process), "AXWindows"));
            !listed.contains(&known.element.0) && ax::is_there(&known.element.0)
        }))
    }

    fn ours_is_next(&self) -> Result<bool> {
        let shown =
            CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
        // SAFETY: texts that are always there.
        let (layer, owner) = unsafe { (kCGWindowLayer, kCGWindowOwnerPID) };
        // The agent and its card, the Dock and open menus are in layers of their own.
        let next = list(shown, kCGNullWindowID).and_then(|windows| {
            let window = windows
                .iter()
                .find(|window| number(window, layer) == Some(0))?;
            number(&window, owner)
        });
        Ok(next.and_then(|process| u32::try_from(process).ok()) == Some(std::process::id()))
    }

    fn leave_ours(&self) -> Result<()> {
        if !self.ours_in_front()? {
            return Ok(());
        }
        // Sky-Dev has no menu bar of its own, so while one of its windows is in
        // use the bar still belongs to the app behind it. That app may have no
        // window: with the Finder, it is the desktop.
        let Some(app) = NSWorkspace::sharedWorkspace()
            .menuBarOwningApplication()
            .filter(|app| !is_ours(app))
        else {
            return Ok(());
        };
        let process = app.processIdentifier();
        let start = Instant::now();
        while front().is_none_or(|app| app.processIdentifier() != process) {
            if start.elapsed() > RAISE_TIMEOUT {
                return Err(PlatformError::system(
                    "Leaving the card",
                    "macOS did not allow it",
                ));
            }
            // Its windows stay as they are, and the one it used last gets the
            // keyboard.
            ax::set(&connect(process), "AXFrontmost", CFBoolean::new(true));
            app.activateWithOptions(NSApplicationActivationOptions::empty());
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    fn bring_to_front(&self, window: WindowId) -> Result<()> {
        let window = self.known.find(window).ok_or(PlatformError::NoWindow)?;
        let app = connect(window.process);
        let (yes, no) = (CFBoolean::new(true), CFBoolean::new(false));
        if ax::flag(attribute(&window.element.0, "AXMinimized")) == Some(true) {
            ax::set(&window.element.0, "AXMinimized", no);
        }
        for status in [
            ax::act(&window.element.0, "AXRaise"),
            ax::set(&window.element.0, "AXMain", yes),
            // Works from an app that is not in front itself, unlike asking the
            // app to activate.
            ax::set(&app, "AXFrontmost", yes),
        ] {
            if status == AXError::InvalidUIElement {
                return Err(PlatformError::NoWindow);
            }
        }

        let start = Instant::now();
        while front().is_none_or(|app| app.processIdentifier() != window.process) {
            if start.elapsed() > RAISE_TIMEOUT {
                return Err(PlatformError::system(
                    "Switching the window",
                    "macOS did not allow it",
                ));
            }
            if let Some(app) =
                NSRunningApplication::runningApplicationWithProcessIdentifier(window.process)
            {
                app.activateWithOptions(NSApplicationActivationOptions::empty());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    fn open(&self, name: &str, quietly: bool) -> Result<()> {
        // A path would start anything, not only an installed app.
        if name.contains('/') {
            return Err(PlatformError::NoSuchApp(name.to_owned()));
        }
        let mut command = Command::new("/usr/bin/open");
        if quietly {
            command.arg("-g");
        }
        let output = command
            .args(["-a", name])
            .output()
            .map_err(|error| PlatformError::system("Opening the app", error))?;
        if output.status.success() {
            Ok(())
        } else {
            // What it says about that has the name in it.
            tracing::warn!(code = output.status.code(), "could not open the app");
            Err(PlatformError::NoSuchApp(name.to_owned()))
        }
    }
}

/// Whose window a click would reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Us,
    /// The process of another app.
    App(i32),
}

/// Whose window a click at a point would reach. macOS leaves out windows that
/// let clicks through.
///
/// Has to be asked before looking for a control there: macOS answers questions
/// about our own windows on the thread that asks, and they may only be used on
/// the main thread. The app would crash.
pub fn who_is_at(point: Point) -> Option<Owner> {
    let (number, ours) = run_on_main(|mtm| {
        // This counts from the bottom of the main display.
        let height = CGDisplayBounds(CGMainDisplayID()).size.height;
        let point = NSPoint::new(point.x, height - point.y);
        let number = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(point, 0, mtm);
        let ours = NSApplication::sharedApplication(mtm).windowWithWindowNumber(number);
        (number, ours.is_some())
    });
    if ours {
        return Some(Owner::Us);
    }
    let process = CGWindowID::try_from(number).ok().and_then(owner_of)?;
    NSRunningApplication::runningApplicationWithProcessIdentifier(process)
        // The menu bar is drawn by the system for the app that has it.
        .or_else(|| NSWorkspace::sharedWorkspace().menuBarOwningApplication())
        .map(|app| {
            if is_ours(&app) {
                Owner::Us
            } else {
                Owner::App(app.processIdentifier())
            }
        })
}

/// The process of a window, by the number that the system gives it.
fn owner_of(window: CGWindowID) -> Option<i32> {
    let windows = list(CGWindowListOption::OptionIncludingWindow, window)?;
    // SAFETY: a text that is always there.
    number(&*windows.get(0)?, unsafe { kCGWindowOwnerPID })
}

/// What the system says about a window.
type Facts = CFDictionary<CFString, CFType>;

/// Windows from front to back.
fn list(which: CGWindowListOption, window: CGWindowID) -> Option<CFRetained<CFArray<Facts>>> {
    let list = CGWindowListCopyWindowInfo(which, window)?;
    // SAFETY: Apple documents a list of dictionaries that have texts as keys.
    Some(unsafe { CFRetained::cast_unchecked(list) })
}

fn number(window: &Facts, name: &CFString) -> Option<i32> {
    ax::cast::<CFNumber>(window.get(name)?)?.as_i32()
}

pub fn front() -> Option<Retained<NSRunningApplication>> {
    NSWorkspace::sharedWorkspace().frontmostApplication()
}

/// Spotlight, while it is open. It lies over the app in front, and macOS goes on
/// calling that one the one in front, although the keyboard is here.
pub fn spotlight() -> Option<Retained<NSRunningApplication>> {
    let name = NSString::from_str("com.apple.Spotlight");
    let app = NSRunningApplication::runningApplicationsWithBundleIdentifier(&name).firstObject()?;
    let process = app.processIdentifier();
    attribute(&connect(process), "AXFocusedWindow")?;
    // SAFETY: takes no arguments.
    let system = unsafe { AXUIElement::new_system_wide() };
    let focused = ax::element(attribute(&system, "AXFocusedUIElement"))?;
    (ax::process(&focused) == Some(process)).then_some(app)
}

pub fn is_ours(app: &NSRunningApplication) -> bool {
    u32::try_from(app.processIdentifier()) == Ok(std::process::id())
}

/// The name that an app has on the disk, such as "Passwords". The one that people
/// see depends on their language, and no rule could compare it.
pub fn name(app: &NSRunningApplication) -> String {
    app.bundleURL()
        .and_then(|bundle| bundle.URLByDeletingPathExtension())
        .and_then(|bundle| bundle.lastPathComponent())
        .or_else(|| app.localizedName())
        .map(|name| name.to_string())
        .unwrap_or_default()
}

/// Whether an app must not be seen. The user may have written the name that they
/// see, which depends on their language.
pub fn is_hidden(app: &NSRunningApplication) -> bool {
    let shown = app.localizedName().map(|name| name.to_string());
    is_hidden_by_names(&[&name(app), &shown.unwrap_or_default()])
}

/// The same for a process.
pub fn is_hidden_process(process: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(process)
        .is_some_and(|app| is_hidden(&app))
}

/// The processes that have a window on the screen.
pub fn on_screen() -> HashSet<i32> {
    // SAFETY: a text that is always there.
    let owner = unsafe { kCGWindowOwnerPID };
    list(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID)
        .map(|windows| {
            let owners = windows.iter().filter_map(|window| number(&window, owner));
            owners.collect()
        })
        .unwrap_or_default()
}

/// The windows of ordinary apps from back to front, and whether people work in
/// them. The others are menus, and what some apps draw over all the others. What
/// the system itself draws, such as the Dock, is not among them.
pub fn back_to_front() -> Vec<(CGWindowID, bool)> {
    let shown = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    // SAFETY: texts that are always there.
    let (layer, owner, id) = unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowNumber) };
    // Many windows are of one app.
    let mut ordinary: HashMap<i32, bool> = HashMap::new();
    let Some(windows) = list(shown, kCGNullWindowID) else {
        return Vec::new();
    };
    let mut found: Vec<_> = windows
        .iter()
        .filter_map(|window| {
            let process = number(&window, owner)?;
            let is_ordinary = *ordinary.entry(process).or_insert_with(|| {
                NSRunningApplication::runningApplicationWithProcessIdentifier(process).is_some_and(
                    |app| app.activationPolicy() == NSApplicationActivationPolicy::Regular,
                )
            });
            // The desktop is below zero.
            let layer = number(&window, layer)?;
            let id = CGWindowID::try_from(number(&window, id)?).ok()?;
            (is_ordinary && layer >= 0).then_some((id, layer == 0))
        })
        .collect();
    found.reverse();
    found
}

/// The same for a process.
pub fn name_of(process: i32) -> Option<String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(process).map(|app| name(&app))
}

/// The accessibility side of an app. Asking the app itself waits half a second
/// at most.
pub fn connect(process: i32) -> CFRetained<AXUIElement> {
    // SAFETY: any process number is allowed. Calls to it fail if it is gone.
    let app = unsafe { AXUIElement::new_application(process) };
    // SAFETY: a plain setting, for this one object.
    let limited = unsafe { app.set_messaging_timeout(0.5) };
    if limited != AXError::Success {
        tracing::debug!(code = limited.0, "could not limit the waiting time");
    }
    app
}

/// Waits for an app that is busy, for example because it has just started or
/// opens a menu.
pub fn main_window(app: &AXUIElement) -> Option<CFRetained<AXUIElement>> {
    const PATIENCE: Duration = Duration::from_secs(4);
    let start = Instant::now();
    // Whether it had time for the question before.
    let mut had_time = false;
    loop {
        let window = attribute(app, "AXFocusedWindow").or_else(|| attribute(app, "AXMainWindow"));
        if window.is_some() || start.elapsed() > PATIENCE {
            return ax::element(window);
        }
        // It may have been too busy to answer, and have time again just now. So
        // "no window" only counts if it had time before and after.
        let has_time = !ax::is_busy(app);
        if had_time && has_time {
            return None;
        }
        if !has_time {
            thread::sleep(Duration::from_millis(200));
        }
        had_time = has_time;
    }
}
