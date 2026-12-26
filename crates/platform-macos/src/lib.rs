//! macOS implementation of `sky-platform`. Compiles to nothing elsewhere.
#![cfg(target_os = "macos")]

mod accessibility;
mod apps;
mod ax;
mod capture;
mod input;
mod layout;
mod permissions;
mod presence;
mod speech;
mod watch;

use std::sync::Arc;

use sky_platform::Platform;

#[must_use]
pub fn platform() -> Platform {
    let known = Arc::<ax::KnownWindows>::default();
    Platform {
        capture: Box::new(capture::ScreenCapture {
            known: known.clone(),
        }),
        input: Box::new(input::SystemInput::default()),
        accessibility: Box::new(accessibility::WindowReader::new(known.clone())),
        apps: Box::new(apps::SystemApps { known }),
        permissions: Box::new(permissions::SystemPermissions),
        watch: Box::new(watch::InputWatch),
        speech: Box::new(speech::SystemVoice::default()),
        presence: Box::new(presence::SystemPresence),
    }
}
