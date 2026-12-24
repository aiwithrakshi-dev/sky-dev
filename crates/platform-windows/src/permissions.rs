//! Windows only asks about the microphone.

use ::windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, PCWSTR, w},
};
use sky_platform::{Access, Permission, PermissionStatus, Permissions, PlatformError, Result};

const MICROPHONE: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

pub struct SystemPermissions;

impl Permissions for SystemPermissions {
    fn list(&self) -> Vec<PermissionStatus> {
        // The switch for this PC, the one for this user, and the one for
        // desktop apps. Any of them can turn the microphone off.
        let desktop_apps = format!(r"{MICROPHONE}\NonPackaged");
        let denied = [
            (HKEY_LOCAL_MACHINE, MICROPHONE),
            (HKEY_CURRENT_USER, MICROPHONE),
            (HKEY_CURRENT_USER, &desktop_apps),
        ]
        .into_iter()
        .any(|(root, path)| read(root, path).as_deref() == Some("Deny"));
        vec![PermissionStatus {
            permission: Permission::Microphone,
            access: if denied {
                Access::Denied
            } else {
                Access::Granted
            },
            required: false,
        }]
    }

    fn request(&self, permission: Permission) -> Result<()> {
        if permission != Permission::Microphone {
            return Ok(());
        }
        // SAFETY: every string is valid for the whole call.
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("ms-settings:privacy-microphone"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        // Values above 32 mean success.
        if result.0 as usize > 32 {
            Ok(())
        } else {
            Err(PlatformError::system(
                "Opening Windows Settings",
                format!("error {}", result.0 as usize),
            ))
        }
    }
}

fn read(root: HKEY, path: &str) -> Option<String> {
    let mut text = [0_u16; 32];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: `bytes` is the size of `text`, and Windows writes no further.
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(path),
            w!("Value"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&raw mut bytes),
        )
    };
    let text = String::from_utf16_lossy(text.get(..bytes as usize / 2)?);
    (status == ERROR_SUCCESS).then(|| text.trim_end_matches('\0').to_owned())
}
