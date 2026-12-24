//! Which program a window belongs to, and whether Sky-Dev may control it.

use std::path::Path;

use ::windows::{
    Win32::{
        Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, HWND},
        Security::{
            GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
            TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel,
        },
        System::Threading::{
            GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    },
    core::{Error, PWSTR, Result},
};

/// Closes the handle when dropped.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: this type is the only owner of the handle.
        if let Err(error) = unsafe { CloseHandle(self.0) } {
            tracing::warn!(%error, "could not close a handle");
        }
    }
}

pub fn id_of(window: HWND) -> u32 {
    let mut id = 0;
    // SAFETY: `id` outlives the call. An invalid window leaves it at zero.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut id)) };
    id
}

fn open(id: u32) -> Result<Handle> {
    // SAFETY: takes no pointers.
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.map(Handle)
}

/// The program's file name without `.exe`.
pub fn name(id: u32) -> Result<String> {
    let process = open(id)?;
    let mut path = [0; 1024];
    let mut length = path.len() as u32;
    // SAFETY: `length` is the size of `path`, and Windows writes no further.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &raw mut length,
        )?;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    Ok(Path::new(&path)
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default())
}

/// Windows drops input sent to a program that runs with more rights.
pub fn has_more_rights_than_us(id: u32) -> bool {
    // SAFETY: takes no arguments.
    let own = integrity(unsafe { GetCurrentProcessId() });
    match (own, integrity(id)) {
        (Ok(own), Ok(other)) => other > own,
        // Only programs with more rights hide their level.
        (Ok(_), Err(error)) => error.code() == E_ACCESSDENIED,
        (Err(_), _) => false,
    }
}

fn integrity(id: u32) -> Result<u32> {
    let process = open(id)?;
    let mut token = HANDLE::default();
    // SAFETY: `token` outlives the call.
    unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &raw mut token)? };
    let token = Handle(token);

    // u64 keeps the buffer aligned for the structure Windows writes into it.
    let mut buffer = [0_u64; 16];
    let mut length = 0;
    // SAFETY: the size passed is the size of the buffer.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &raw mut length,
        )?;
    }
    // SAFETY: on success the buffer starts with this structure, and the
    // identifier it points to is also inside the buffer.
    unsafe {
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let count = *GetSidSubAuthorityCount(label.Label.Sid);
        let Some(last) = count.checked_sub(1) else {
            return Err(Error::from_hresult(E_ACCESSDENIED));
        };
        Ok(*GetSidSubAuthority(label.Label.Sid, u32::from(last)))
    }
}
