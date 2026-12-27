//! macOS implementation of `sky-platform`. Compiles to nothing elsewhere.
#![cfg(target_os = "macos")]

mod accessibility;
mod capture;
mod input;
mod permissions;
mod watch;

use sky_platform::Platform;

#[must_use]
pub fn platform() -> Platform {
    Platform {
        capture: Box::new(capture::ScreenCapture),
        input: Box::new(input::SystemInput::default()),
        accessibility: Box::new(accessibility::WindowReader::default()),
        permissions: Box::new(permissions::SystemPermissions),
        watch: Box::new(watch::InputWatch),
    }
}
