//! Tells whether somebody can be in front of the screen.

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use sky_platform::Presence;
use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HANDLE},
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
            SystemServices::{GUID_SESSION_DISPLAY_STATUS, PowerMonitorOff},
        },
        UI::WindowsAndMessaging::{
            DEVICE_NOTIFY_CALLBACK, PBT_POWERSETTINGCHANGE, SPI_GETSCREENSAVERRUNNING,
            SPI_GETSCREENSAVESECURE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        },
    },
    core::{BOOL, PWSTR, Result},
};

/// What Windows said last. The displays count as on until it says something.
static DISPLAYS_ARE_OFF: AtomicBool = AtomicBool::new(false);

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
    fn is_locked(&self) -> bool {
        needs_the_password(session(), has_a_locked_screen_saver())
    }

    fn is_dark(&self) -> bool {
        DISPLAYS_ARE_OFF.load(Ordering::Relaxed)
    }
}

/// Works out the answer from what Windows says. It may say nothing about the session.
fn needs_the_password(
    session: Option<(WTS_CONNECTSTATE_CLASS, u32)>,
    has_a_locked_screen_saver: bool,
) -> bool {
    let is_shut = session.is_some_and(|(connection, lock)| {
        // Another user has the screen, or whoever worked from afar has left.
        connection == WTSDisconnected || lock == WTS_SESSIONSTATE_LOCK
    });
    is_shut || has_a_locked_screen_saver
}

/// How this session is connected, and whether it is locked.
///
/// `OpenInputDesktop` does not tell. The lock screen is on the same desktop as all programs,
/// since Windows 10. And when Windows asks whether a program may change the computer, it does
/// that on another one, but somebody is there. They may want to say "stop".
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
        session
    };
    session.map(|told| (told.SessionState, told.SessionFlags as u32))
}

/// Whether a screen saver runs that asks for the password at its end.
fn has_a_locked_screen_saver() -> bool {
    let questions = [SPI_GETSCREENSAVERRUNNING, SPI_GETSCREENSAVESECURE];
    questions.into_iter().all(|question| {
        let mut answer = BOOL::default();
        // SAFETY: Windows answers both with a BOOL, and `answer` outlives the call.
        let asked = unsafe {
            SystemParametersInfoW(
                question,
                0,
                Some((&raw mut answer).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
            )
        };
        asked.is_ok() && answer.as_bool()
    })
}

/// Keeps [`DISPLAYS_ARE_OFF`] up to date until it is dropped.
struct DisplayWatch(HPOWERNOTIFY);

impl DisplayWatch {
    fn start() -> Result<Self> {
        let recipient = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_change),
            Context: ptr::from_ref(&DISPLAYS_ARE_OFF).cast_mut().cast(),
        };
        let mut handle = ptr::null_mut();
        // SAFETY: `on_change` has the right signature. What it gets lives as long as the
        // program. Windows only reads `recipient`, and keeps a copy of it.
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
    are_off: *const c_void,
    kind: u32,
    setting: *const c_void,
) -> u32 {
    let setting = setting.cast::<POWERBROADCAST_SETTING>();
    if kind == PBT_POWERSETTINGCHANGE {
        // SAFETY: Windows passes this structure with this kind. Its last field is only the
        // first byte of as many as it says. `are_off` is what `start` has given.
        unsafe {
            if (*setting).DataLength as usize == size_of::<i32>() {
                let state = (&raw const (*setting).Data).cast::<i32>().read_unaligned();
                let are_off = &*are_off.cast::<AtomicBool>();
                // They can also be dimmed, and then they are still on.
                are_off.store(state == PowerMonitorOff.0, Ordering::Relaxed);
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
                SystemServices::{PowerMonitorDim, PowerMonitorOn},
            },
            UI::WindowsAndMessaging::PBT_APMSUSPEND,
        },
        core::GUID,
    };

    use super::*;

    #[test]
    fn a_locked_computer_is_told_from_one_that_is_in_use() {
        let in_use = Some((WTSActive, WTS_SESSIONSTATE_UNLOCK));
        let locked = Some((WTSActive, WTS_SESSIONSTATE_LOCK));
        let left = Some((WTSDisconnected, WTS_SESSIONSTATE_UNLOCK));
        let unsure = Some((WTSActive, WTS_SESSIONSTATE_UNKNOWN));
        for (session, has_a_locked_screen_saver, is_locked) in [
            (in_use, false, false),
            (in_use, true, true),
            (locked, false, true),
            (left, false, true),
            // What Windows does not say counts for nothing.
            (unsure, false, false),
            (None, false, false),
            (None, true, true),
        ] {
            assert_eq!(
                needs_the_password(session, has_a_locked_screen_saver),
                is_locked,
                "{session:?} {has_a_locked_screen_saver}"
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
        const CHANGE: u32 = PBT_POWERSETTINGCHANGE;
        let are_off = AtomicBool::new(false);
        for (kind, length, state, is_dark) in [
            (CHANGE, 4, PowerMonitorOff, true),
            (CHANGE, 4, PowerMonitorOn, false),
            (CHANGE, 4, PowerMonitorOff, true),
            (CHANGE, 4, PowerMonitorDim, false),
            // Something else.
            (CHANGE, 1, PowerMonitorOff, false),
            (PBT_APMSUSPEND, 4, PowerMonitorOff, false),
        ] {
            let setting = Setting {
                of: GUID_SESSION_DISPLAY_STATUS,
                length,
                state: state.0,
            };
            // SAFETY: both are what `on_change` expects, and outlive the call.
            let answer = unsafe {
                on_change(
                    ptr::from_ref(&are_off).cast(),
                    kind,
                    ptr::from_ref(&setting).cast(),
                )
            };
            assert_eq!(answer, ERROR_SUCCESS.0);
            assert_eq!(are_off.load(Ordering::Relaxed), is_dark, "{kind} {state:?}");
        }
    }

    /// Whether anybody can be there is up to the machine that runs this: where nobody touches
    /// anything, the displays may be off. So this only shows that Windows can be asked, and
    /// what it says.
    #[test]
    fn a_real_windows_can_be_asked() {
        let presence = SystemPresence::start();
        // Windows tells about the displays in a moment, on another thread.
        thread::sleep(Duration::from_millis(500));
        println!("session: {:?}", session());
        println!("locked: {}", presence.is_locked());
        println!("dark: {}", presence.is_dark());
    }
}
