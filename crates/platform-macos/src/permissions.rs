//! The four macOS permissions Sky-Dev can use.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{
    CGPreflightListenEventAccess, CGPreflightScreenCaptureAccess, CGRequestListenEventAccess,
    CGRequestScreenCaptureAccess,
};
use objc2_foundation::{NSString, NSURL};
use sky_platform::{Access, Permission, PermissionStatus, Permissions, PlatformError, Result};

pub struct SystemPermissions;

impl Permissions for SystemPermissions {
    fn list(&self) -> Vec<PermissionStatus> {
        // SAFETY: takes no arguments.
        let trusted = unsafe { AXIsProcessTrusted() };
        [
            (
                Permission::ScreenRecording,
                granted(CGPreflightScreenCaptureAccess()),
                true,
            ),
            (Permission::Accessibility, granted(trusted), true),
            (Permission::Microphone, microphone(), false),
            (
                Permission::InputMonitoring,
                granted(CGPreflightListenEventAccess()),
                false,
            ),
        ]
        .into_iter()
        .map(|(permission, access, required)| PermissionStatus {
            permission,
            access,
            required,
        })
        .collect()
    }

    fn request(&self, permission: Permission) -> Result<()> {
        // The first request shows a prompt. Later ones do nothing, so the
        // settings page is opened as well.
        let page = match permission {
            Permission::ScreenRecording => {
                CGRequestScreenCaptureAccess();
                "Privacy_ScreenCapture"
            }
            Permission::Accessibility => {
                // SAFETY: the key and value have the types macOS documents.
                unsafe {
                    let options = CFDictionary::from_slices(
                        &[kAXTrustedCheckOptionPrompt],
                        &[CFBoolean::new(true)],
                    );
                    AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
                }
                "Privacy_Accessibility"
            }
            Permission::Microphone => {
                if microphone() == Access::NotAsked {
                    return ask_for_microphone();
                }
                "Privacy_Microphone"
            }
            Permission::InputMonitoring => {
                CGRequestListenEventAccess();
                "Privacy_ListenEvent"
            }
        };
        open_settings(page)
    }
}

/// macOS does not say whether a missing permission was refused or never asked
/// for.
fn granted(granted: bool) -> Access {
    if granted {
        Access::Granted
    } else {
        Access::Denied
    }
}

fn microphone() -> Access {
    // SAFETY: a constant macOS sets before the app starts.
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return Access::Denied;
    };
    // SAFETY: audio is one of the two types this accepts.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) } {
        AVAuthorizationStatus::Authorized => Access::Granted,
        AVAuthorizationStatus::NotDetermined => Access::NotAsked,
        _ => Access::Denied,
    }
}

fn ask_for_microphone() -> Result<()> {
    // SAFETY: a constant macOS sets before the app starts.
    let audio = unsafe { AVMediaTypeAudio }
        .ok_or_else(|| PlatformError::system("Asking for the microphone", "it is unavailable"))?;
    // The Doctor screen notices the answer by checking again.
    let ignore = RcBlock::new(|_: Bool| {});
    // SAFETY: the block may run on any thread.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &ignore) };
    Ok(())
}

fn open_settings(page: &str) -> Result<()> {
    let address = format!("x-apple.systempreferences:com.apple.preference.security?{page}");
    let opened = NSURL::URLWithString(&NSString::from_str(&address))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url));
    if opened {
        Ok(())
    } else {
        Err(PlatformError::system(
            "Opening System Settings",
            "macOS refused",
        ))
    }
}
