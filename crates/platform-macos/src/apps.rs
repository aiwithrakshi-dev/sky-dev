//! Starts apps, and lists and raises their windows.

use std::{
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
    NSWorkspace,
};
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFBoolean, CFRetained};
use sky_platform::{Apps, OpenWindow, PlatformError, Result, WindowId, is_password_manager};

use crate::ax::{self, KnownWindows, attribute, text};

const RAISE_TIMEOUT: Duration = Duration::from_millis(1500);

pub struct SystemApps {
    pub known: Arc<KnownWindows>,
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
                && !is_password_manager(&name(app))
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
            tracing::warn!(
                reason = %String::from_utf8_lossy(&output.stderr),
                "could not open the app"
            );
            Err(PlatformError::NoSuchApp(name.to_owned()))
        }
    }
}

pub fn front() -> Option<Retained<NSRunningApplication>> {
    NSWorkspace::sharedWorkspace().frontmostApplication()
}

pub fn is_ours(app: &NSRunningApplication) -> bool {
    u32::try_from(app.processIdentifier()) == Ok(std::process::id())
}

pub fn name(app: &NSRunningApplication) -> String {
    app.localizedName()
        .map(|name| name.to_string())
        .unwrap_or_default()
}

/// The accessibility side of an app. Asking it waits half a second at most.
pub fn connect(process: i32) -> CFRetained<AXUIElement> {
    // SAFETY: any process number is allowed. Calls to it fail if it is gone.
    let app = unsafe { AXUIElement::new_application(process) };
    // SAFETY: a plain setting. Everything inside the app inherits it.
    let limited = unsafe { app.set_messaging_timeout(0.5) };
    if limited != AXError::Success {
        tracing::debug!(code = limited.0, "could not limit the waiting time");
    }
    app
}

/// Waits for an app that is busy, for example because it has just started.
pub fn main_window(app: &AXUIElement) -> Option<CFRetained<AXUIElement>> {
    const PATIENCE: Duration = Duration::from_secs(4);
    let start = Instant::now();
    loop {
        let window = attribute(app, "AXFocusedWindow").or_else(|| attribute(app, "AXMainWindow"));
        if window.is_some() || !ax::is_busy(app) || start.elapsed() > PATIENCE {
            return ax::element(window);
        }
        thread::sleep(Duration::from_millis(200));
    }
}
