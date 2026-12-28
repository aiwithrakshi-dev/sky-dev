//! What Windows starts by itself when somebody signs in, as far as it is about Sky-Dev.

use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegGetValueW,
        },
    },
    core::HSTRING,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// What the user has switched on and off in the settings of Windows or in the Task Manager.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Nobody has a longer path to an app.
const LONGEST: usize = 2048;

/// What Windows knows about an app that may start at login.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoginEntry {
    /// The command that it runs. `None` if there is none.
    pub command: Option<String>,
    /// The user has switched it off outside of the app.
    pub is_switched_off: bool,
}

/// Reads what there is under this name.
#[must_use]
pub fn login_entry(name: &str) -> LoginEntry {
    let command = read(RUN, name, RRF_RT_REG_SZ).map(|bytes| {
        let (letters, _) = bytes.as_chunks::<2>();
        let letters: Vec<u16> = letters.iter().map(|it| u16::from_le_bytes(*it)).collect();
        String::from_utf16_lossy(&letters)
            .trim_end_matches('\0')
            .to_owned()
    });
    let approved = read(APPROVED, name, RRF_RT_REG_BINARY);
    LoginEntry {
        command,
        // 2 and 6 are on, 3 and 7 are off.
        is_switched_off: approved.is_some_and(|bytes| bytes.first().is_some_and(|it| it & 1 == 1)),
    }
}

fn read(path: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut bytes = vec![0_u8; LONGEST];
    let mut size = u32::try_from(bytes.len()).ok()?;
    // SAFETY: the buffer is as large as `size` says, and Windows writes no more than that.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            &HSTRING::from(name),
            kind,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    bytes.truncate(size as usize);
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_that_nobody_knows_has_no_entry() {
        let nobody = login_entry("An app that nobody has ever installed 4711");
        assert_eq!(nobody, LoginEntry::default());
    }
}
