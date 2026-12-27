//! Windows implementation of `sky-platform`. Compiles to nothing elsewhere.
#![cfg(windows)]

mod accessibility;
mod apps;
mod capture;
mod input;
mod open_windows;
mod permissions;
mod process;
mod speech;
mod watch;
mod worker;

use sky_platform::{Platform, PlatformError};

/// Starts the Windows services Sky-Dev uses.
#[must_use]
pub fn platform() -> Platform {
    Platform {
        capture: Box::new(capture::ScreenCapture::start()),
        input: Box::new(input::SystemInput::default()),
        accessibility: Box::new(accessibility::WindowReader::start()),
        apps: Box::new(apps::SystemApps::start()),
        permissions: Box::new(permissions::SystemPermissions),
        watch: Box::new(watch::InputWatch),
        speech: Box::new(speech::SystemVoice::start()),
    }
}

/// Names the step a Windows error came from.
fn failed(action: &'static str) -> impl Fn(windows::core::Error) -> PlatformError {
    move |error| {
        tracing::warn!(action, code = %error.code(), "Windows call failed");
        PlatformError::system(action, error.message())
    }
}
