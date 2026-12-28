//! Windows implementation of `sky-platform`. Compiles to nothing elsewhere.
#![cfg(windows)]

mod accessibility;
mod apps;
mod capture;
mod input;
mod last_front;
mod login;
mod open_windows;
mod permissions;
mod presence;
mod process;
mod speech;
mod watch;
mod worker;

pub use login::{LoginEntry, login_entry};

use sky_platform::{Platform, PlatformError};
use windows::UI::ViewManagement::UISettings;

/// Starts the Windows services Sky-Dev uses.
#[must_use]
pub fn platform() -> Platform {
    last_front::start();
    Platform {
        capture: Box::new(capture::ScreenCapture::start()),
        input: Box::new(input::SystemInput::default()),
        accessibility: Box::new(accessibility::WindowReader::start()),
        apps: Box::new(apps::SystemApps::start()),
        permissions: Box::new(permissions::SystemPermissions),
        watch: Box::new(watch::InputWatch),
        speech: Box::new(speech::SystemVoice::start()),
        presence: Box::new(presence::SystemPresence::start()),
    }
}

/// How much larger than usual the user wants text to be, which is a setting of
/// its own beside the scaling of a display. Web pages in our windows get larger
/// by this much as well, and nothing else tells.
#[must_use]
pub fn text_scale() -> f64 {
    UISettings::new()
        .and_then(|settings| settings.TextScaleFactor())
        .inspect_err(|error| tracing::warn!(%error, "could not read the size of text"))
        .unwrap_or(1.0)
}

/// Names the step a Windows error came from.
fn failed(action: &'static str) -> impl Fn(windows::core::Error) -> PlatformError {
    move |error| {
        tracing::warn!(action, code = %error.code(), "Windows call failed");
        PlatformError::system(action, error.message())
    }
}
