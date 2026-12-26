//! Tells whether somebody can be in front of the screen.

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicI32, Ordering},
};

use sky_platform::Presence;
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, ERROR_SUCCESS, HANDLE},
        System::{
            Power::{
                DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, POWERBROADCAST_SETTING,
                PowerSettingRegisterNotification, PowerSettingUnregisterNotification,
            },
            RemoteDesktop::{
                WTS_CONNECTSTATE_CLASS, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
                WTSDisconnected, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW,
                WTSSessionInfoEx,
            },
            StationsAndDesktops::{
                CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS,
                GetUserObjectInformationW, OpenInputDesktop, UOI_NAME,
            },
            SystemServices::{GUID_SESSION_DISPLAY_STATUS, PowerMonitorOff, PowerMonitorOn},
        },
        UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_POWERSETTINGCHANGE},
    },
    core::{PWSTR, Result},
};

/// The desktop that all programs are on.
const USUAL: &str = "Default";
/// The one on which Windows asks for a password, or whether a program may change the computer.
const OF_WINDOWS: &str = "Winlogon";

/// What Windows said last about the displays. They count as on until it says something.
static DISPLAYS: AtomicI32 = AtomicI32::new(PowerMonitorOn.0);

pub struct SystemPresence {
    /// `None` if Windows does not tell about the displays.
    _displays: Option<DisplayWatch>,
}

impl SystemPresence {
    pub fn start() -> Self {
        let displays = DisplayWatch::start()
            .inspect_err(|error| tracing::warn!(%error, "cannot tell when the displays are off"));
        Self {
            _displays: displays.ok(),
        }
    }
}

impl Presence for SystemPresence {
    fn is_away(&self) -> bool {
        nobody_can_be_there(
            session(),
            desktop().as_deref(),
            DISPLAYS.load(Ordering::Relaxed),
        )
    }
}

/// Works out the answer from what Windows says. `None` is what it does not say.
fn nobody_can_be_there(
    session: Option<(WTS_CONNECTSTATE_CLASS, u32)>,
    desktop: Option<&str>,
    displays: i32,
) -> bool {
    let is_shut = session.is_some_and(|(connection, lock)| {
        connection == WTSDisconnected || lock == WTS_SESSIONSTATE_LOCK
    });
    let is_elsewhere = desktop.is_some_and(|name| !name.eq_ignore_ascii_case(USUAL));
    is_shut || is_elsewhere || displays == PowerMonitorOff.0
}

/// How this session is connected, and whether it is locked. The desktop does not tell that:
/// the lock screen is on the usual one, and only the question for the password is not.
fn session() -> Option<(WTS_CONNECTSTATE_CLASS, u32)> {
    let (mut answer, mut size) = (PWSTR::null(), 0);
    // SAFETY: both outlive the call.
    let asked = unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &raw mut answer,
            &raw mut size,
        )
    };
    if let Err(error) = asked {
        tracing::debug!(%error, "Windows does not say whether it is locked");
        return None;
    }
    let answer = answer.0.cast::<WTSINFOEXW>();
    // SAFETY: this structure is what Windows answers here with, `size` says whether all of
    // it is there, and it is freed once, after its last use.
    let session = unsafe {
        let is_whole = size as usize >= size_of::<WTSINFOEXW>();
        let session = is_whole.then(|| (*answer).Data.WTSInfoExLevel1);
        WTSFreeMemory(answer.cast());
        session?
    };
    Some((session.SessionState, session.SessionFlags as u32))
}

/// The name of the desktop that has the keyboard.
fn desktop() -> Option<String> {
    let flags = DESKTOP_CONTROL_FLAGS::default();
    // SAFETY: takes no pointers.
    let desktop = match unsafe { OpenInputDesktop(flags, false, DESKTOP_READOBJECTS) } {
        Ok(desktop) => desktop,
        // Nobody else may open that one.
        Err(error) if error.code() == E_ACCESSDENIED => return Some(OF_WINDOWS.to_owned()),
        Err(error) => {
            tracing::debug!(%error, "Windows does not say which desktop is in use");
            return None;
        }
    };
    let mut name = [0_u16; 256];
    // SAFETY: the size passed is the size of `name`, and Windows writes no further. The
    // handle is closed once, after its last use.
    let (asked, closed) = unsafe {
        let asked = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of_val(&name) as u32,
            None,
        );
        (asked, CloseDesktop(desktop))
    };
    if let Err(error) = closed {
        tracing::warn!(%error, "could not close a handle");
    }
    asked.ok()?;
    let name = String::from_utf16_lossy(&name);
    Some(name.trim_end_matches('\0').to_owned())
}

/// Keeps [`DISPLAYS`] up to date until it is dropped.
struct DisplayWatch(HPOWERNOTIFY);

impl DisplayWatch {
    fn start() -> Result<Self> {
        let recipient = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_change),
            Context: ptr::from_ref(&DISPLAYS).cast_mut().cast(),
        };
        let mut handle = ptr::null_mut();
        // SAFETY: `on_change` has the right signature. It gets the number above, which lives
        // as long as the program. Windows only reads `recipient`, and keeps a copy of it.
        unsafe {
            PowerSettingRegisterNotification(
                // There is one for the displays of the computer itself, too. They are off
                // while somebody uses it from afar.
                &GUID_SESSION_DISPLAY_STATUS,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE(ptr::from_ref(&recipient).cast_mut().cast()),
                &raw mut handle,
            )
        }
        .ok()?;
        Ok(Self(HPOWERNOTIFY(handle as isize)))
    }
}

impl Drop for DisplayWatch {
    fn drop(&mut self) {
        // SAFETY: this type is the only owner of the handle.
        let stopped = unsafe { PowerSettingUnregisterNotification(self.0) };
        if let Err(error) = stopped.ok() {
            tracing::warn!(%error, "could not stop listening to the displays");
        }
    }
}

/// Windows calls this on a thread of its own: once at the beginning, and then after every
/// change.
unsafe extern "system" fn on_change(
    displays: *const c_void,
    kind: u32,
    setting: *const c_void,
) -> u32 {
    let setting = setting.cast::<POWERBROADCAST_SETTING>();
    if kind == PBT_POWERSETTINGCHANGE {
        // SAFETY: Windows passes this structure with this kind. Its last field is only the
        // first byte of as many as it says. `displays` is what `start` has given.
        unsafe {
            if (*setting).DataLength as usize == size_of::<i32>() {
                let state = (&raw const (*setting).Data).cast::<i32>().read_unaligned();
                (*displays.cast::<AtomicI32>()).store(state, Ordering::Relaxed);
            }
        }
    }
    ERROR_SUCCESS.0
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Duration};

    use windows::{
        Win32::{
            System::{
                RemoteDesktop::{WTS_SESSIONSTATE_UNKNOWN, WTS_SESSIONSTATE_UNLOCK, WTSActive},
                SystemServices::PowerMonitorDim,
            },
            UI::WindowsAndMessaging::PBT_APMSUSPEND,
        },
        core::GUID,
    };

    use super::*;

    const ON: i32 = PowerMonitorOn.0;
    const DIMMED: i32 = PowerMonitorDim.0;
    const OFF: i32 = PowerMonitorOff.0;

    #[test]
    fn nobody_can_be_there_while_it_is_locked_or_dark() {
        let in_use = Some((WTSActive, WTS_SESSIONSTATE_UNLOCK));
        let locked = Some((WTSActive, WTS_SESSIONSTATE_LOCK));
        let left = Some((WTSDisconnected, WTS_SESSIONSTATE_UNLOCK));
        let unsure = Some((WTSActive, WTS_SESSIONSTATE_UNKNOWN));
        for (session, desktop, displays, is_away) in [
            (in_use, Some("Default"), ON, false),
            (in_use, Some("Default"), DIMMED, false),
            (in_use, Some("Default"), OFF, true),
            // The lock screen, and the question for the password behind it.
            (locked, Some("Default"), ON, true),
            (locked, Some(OF_WINDOWS), ON, true),
            // Windows asks whether a program may change the computer.
            (in_use, Some(OF_WINDOWS), ON, true),
            (in_use, Some("Screen-saver"), ON, true),
            // Somebody else is logged in as well, and has the screen.
            (left, Some("Default"), ON, true),
            // What Windows does not say counts for nothing.
            (unsure, Some("default"), ON, false),
            (None, None, ON, false),
            (None, Some(OF_WINDOWS), ON, true),
            (None, None, OFF, true),
        ] {
            assert_eq!(
                nobody_can_be_there(session, desktop, displays),
                is_away,
                "{session:?} {desktop:?} {displays}"
            );
        }
    }

    #[test]
    fn what_windows_says_about_the_displays_is_kept() {
        /// The same as `POWERBROADCAST_SETTING`, with all of its last field.
        #[repr(C)]
        struct Setting {
            of: GUID,
            length: u32,
            state: i32,
        }
        const NUMBER: u32 = size_of::<i32>() as u32;
        let displays = AtomicI32::new(ON);
        for (kind, length, state, kept) in [
            (PBT_POWERSETTINGCHANGE, NUMBER, OFF, OFF),
            (PBT_POWERSETTINGCHANGE, NUMBER, ON, ON),
            (PBT_POWERSETTINGCHANGE, NUMBER, DIMMED, DIMMED),
            // Something else.
            (PBT_POWERSETTINGCHANGE, 1, OFF, DIMMED),
            (PBT_APMSUSPEND, NUMBER, OFF, DIMMED),
        ] {
            let setting = Setting {
                of: GUID_SESSION_DISPLAY_STATUS,
                length,
                state,
            };
            // SAFETY: both are what `on_change` expects, and outlive the call.
            let answer = unsafe {
                on_change(
                    ptr::from_ref(&displays).cast(),
                    kind,
                    ptr::from_ref(&setting).cast(),
                )
            };
            assert_eq!(answer, ERROR_SUCCESS.0);
            assert_eq!(displays.load(Ordering::Relaxed), kept, "{kind} {state}");
        }
    }

    /// Whether anybody can be there is up to the machine that runs this: where nobody touches
    /// anything, the displays may be off. So this only shows that Windows can be asked, and
    /// what it says.
    #[test]
    fn a_real_windows_can_be_asked() {
        let presence = SystemPresence::start();
        // Windows answers in a moment, on another thread.
        thread::sleep(Duration::from_millis(500));
        println!("session: {:?}, desktop: {:?}", session(), desktop());
        println!("displays: {}", DISPLAYS.load(Ordering::Relaxed));
        println!("away: {}", presence.is_away());
    }
}
