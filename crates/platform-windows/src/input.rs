//! Mouse and keyboard input through SendInput.

use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use sky_platform::{INPUT_TAG, Input, Key, MouseButton, PlatformError, Point, Result};
use windows::Win32::{
    Foundation::POINT,
    System::SystemInformation::GetTickCount,
    UI::{
        Input::KeyboardAndMouse::{
            GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS,
            KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, LASTINPUTINFO,
            MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
            MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
            MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
            MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
            VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR,
            VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VkKeyScanW,
        },
        WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
            SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA,
        },
    },
};

use crate::failed;

/// When Sky-Dev itself last sent something, as Windows counts time.
static LAST_SENT: AtomicU32 = AtomicU32::new(0);
/// Windows counts it in steps of up to 16 ms.
const SAME_MOMENT: u32 = 50;

#[derive(Default)]
pub struct SystemInput {
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    keys: Vec<VIRTUAL_KEY>,
    buttons: Vec<MouseButton>,
}

impl SystemInput {
    fn held(&self) -> MutexGuard<'_, Held> {
        // The list is still right after a panic, and must stay usable so that
        // keys can be released.
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Input for SystemInput {
    fn idle_for(&self) -> Option<Duration> {
        let mut last = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `last` outlives the call, and says how large it is.
        if !unsafe { GetLastInputInfo(&raw mut last) }.as_bool() {
            return None;
        }
        // The count begins anew after 49 days.
        let after = last
            .dwTime
            .wrapping_sub(LAST_SENT.load(Ordering::Relaxed))
            .wrapping_add(SAME_MOMENT);
        if after <= 2 * SAME_MOMENT {
            return None;
        }
        // SAFETY: takes no arguments.
        let now = unsafe { GetTickCount() };
        Some(Duration::from_millis(now.wrapping_sub(last.dwTime).into()))
    }

    fn pointer(&self) -> Result<Point> {
        let mut position = POINT::default();
        // SAFETY: `position` outlives the call.
        unsafe { GetCursorPos(&raw mut position) }.map_err(failed("Finding the pointer"))?;
        Ok(Point::new(position.x.into(), position.y.into()))
    }

    fn move_to(&self, to: Point) -> Result<()> {
        // SAFETY: takes no pointers.
        let metric = |index| f64::from(unsafe { GetSystemMetrics(index) });
        send(&[mouse(
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            absolute(to.x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN)),
            absolute(to.y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN)),
            0,
        )])
    }

    fn press_button(&self, button: MouseButton) -> Result<()> {
        self.held().buttons.push(button);
        send(&[mouse(down_flag(button), 0, 0, 0)])
    }

    fn release_button(&self, button: MouseButton) -> Result<()> {
        send(&[mouse(up_flag(button), 0, 0, 0)])?;
        self.held().buttons.retain(|held| *held != button);
        Ok(())
    }

    fn click(&self, button: MouseButton, count: u8) -> Result<()> {
        let click = [
            mouse(down_flag(button), 0, 0, 0),
            mouse(up_flag(button), 0, 0, 0),
        ];
        // Sent together, so nothing can come between down and up.
        send(&click.repeat(count.into()))
    }

    fn scroll(&self, right: i32, down: i32) -> Result<()> {
        let step = WHEEL_DELTA as i32;
        let mut events = Vec::new();
        if down != 0 {
            // Windows counts away from the user as positive.
            events.push(mouse(MOUSEEVENTF_WHEEL, 0, 0, -down * step));
        }
        if right != 0 {
            events.push(mouse(MOUSEEVENTF_HWHEEL, 0, 0, right * step));
        }
        send(&events)
    }

    fn press_keys(&self, keys: &[Key]) -> Result<()> {
        let keys = keys
            .iter()
            .map(|key| virtual_key(*key))
            .collect::<Result<Vec<_>>>()?;
        self.held().keys.extend(&keys);
        let down = keys.iter().map(|key| keyboard(*key, false));
        let up = keys.iter().rev().map(|key| keyboard(*key, true));
        send(&down.chain(up).collect::<Vec<_>>())?;
        self.held().keys.retain(|held| !keys.contains(held));
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<()> {
        let mut events = Vec::new();
        for character in text.chars() {
            match character {
                '\n' => events.extend([keyboard(VK_RETURN, false), keyboard(VK_RETURN, true)]),
                '\t' => events.extend([keyboard(VK_TAB, false), keyboard(VK_TAB, true)]),
                '\r' => {}
                _ => {
                    let mut units = [0; 2];
                    for unit in character.encode_utf16(&mut units) {
                        events.push(unicode(*unit, false));
                        events.push(unicode(*unit, true));
                    }
                }
            }
        }
        // An even number, so a pause never leaves a key down.
        events.chunks(64).try_for_each(send)
    }

    fn release_all(&self) -> Result<()> {
        let mut held = self.held();
        let keys = held.keys.iter().rev().map(|key| keyboard(*key, true));
        let buttons = held
            .buttons
            .iter()
            .map(|button| mouse(up_flag(*button), 0, 0, 0));
        let events: Vec<_> = keys.chain(buttons).collect();
        send(&events)?;
        *held = Held::default();
        Ok(())
    }
}

/// Sends an event that changes nothing.
pub fn nudge() -> Result<()> {
    send(&[mouse(MOUSE_EVENT_FLAGS::default(), 0, 0, 0)])
}

/// Windows wants 0 to 65535 across all displays together. Aiming for the
/// middle of the pixel keeps rounding from landing on its neighbour.
fn absolute(position: f64, start: f64, size: f64) -> i32 {
    ((position.floor() - start + 0.5) * 65536.0 / size) as i32
}

fn down_flag(button: MouseButton) -> MOUSE_EVENT_FLAGS {
    match button {
        MouseButton::Left => MOUSEEVENTF_LEFTDOWN,
        MouseButton::Right => MOUSEEVENTF_RIGHTDOWN,
    }
}

fn up_flag(button: MouseButton) -> MOUSE_EVENT_FLAGS {
    match button {
        MouseButton::Left => MOUSEEVENTF_LEFTUP,
        MouseButton::Right => MOUSEEVENTF_RIGHTUP,
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INPUT_TAG as usize,
            },
        },
    }
}

fn keyboard(key: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if [
        VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_DELETE, VK_LWIN,
    ]
    .contains(&key)
    {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // SAFETY: takes no pointers.
    let scan = unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) };
    key_event(key, scan as u16, flags, up)
}

fn unicode(unit: u16, up: bool) -> INPUT {
    key_event(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE, up)
}

fn key_event(key: VIRTUAL_KEY, scan: u16, mut flags: KEYBD_EVENT_FLAGS, up: bool) -> INPUT {
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INPUT_TAG as usize,
            },
        },
    }
}

fn virtual_key(key: Key) -> Result<VIRTUAL_KEY> {
    Ok(match key {
        Key::Control => VK_CONTROL,
        Key::Shift => VK_SHIFT,
        Key::Alt => VK_MENU,
        Key::Meta => VK_LWIN,
        Key::Enter => VK_RETURN,
        Key::Tab => VK_TAB,
        Key::Escape => VK_ESCAPE,
        Key::Space => VK_SPACE,
        Key::Backspace => VK_BACK,
        Key::Delete => VK_DELETE,
        Key::Up => VK_UP,
        Key::Down => VK_DOWN,
        Key::Left => VK_LEFT,
        Key::Right => VK_RIGHT,
        Key::Home => VK_HOME,
        Key::End => VK_END,
        Key::PageUp => VK_PRIOR,
        Key::PageDown => VK_NEXT,
        Key::F(number) => VIRTUAL_KEY(VK_F1.0 + u16::from(number) - 1),
        Key::Char(character) => {
            let missing = PlatformError::NoSuchKey(character);
            let Ok(unit) = u16::try_from(u32::from(character)) else {
                return Err(missing);
            };
            // SAFETY: takes no pointers.
            let found = unsafe { VkKeyScanW(unit) };
            if found == -1 {
                return Err(missing);
            }
            // The high byte says which modifiers the character needs. The
            // caller names those itself.
            VIRTUAL_KEY(found as u16 & 0xFF)
        }
    })
}

fn send(events: &[INPUT]) -> Result<()> {
    if events.is_empty() {
        return Ok(());
    }
    // SAFETY: takes no arguments.
    LAST_SENT.store(unsafe { GetTickCount() }, Ordering::Relaxed);
    // SAFETY: the size passed is the size of one event.
    let sent = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
    if sent as usize == events.len() {
        Ok(())
    } else {
        Err(PlatformError::InputRefused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pixel_is_reachable() {
        // Start and size of all displays together.
        for (start, size) in [
            (0, 1920),
            (0, 2560),
            (-2560, 6400),
            (-1080, 3240),
            (0, 15360),
        ] {
            for pixel in start..start + size {
                let sent = absolute(pixel.into(), start.into(), size.into());
                // How Windows turns it back into a pixel.
                let landed = i64::from(sent) * i64::from(size) / 65536 + i64::from(start);
                assert_eq!(landed, i64::from(pixel), "{size} wide, starting at {start}");
            }
        }
    }

    #[test]
    fn function_and_letter_keys_are_found() {
        assert_eq!(virtual_key(Key::F(1)), Ok(VK_F1));
        assert_eq!(virtual_key(Key::F(20)), Ok(VIRTUAL_KEY(0x83)));
        assert_eq!(virtual_key(Key::Char('a')), Ok(VIRTUAL_KEY(0x41)));
        assert_eq!(
            virtual_key(Key::Char('𝄞')),
            Err(PlatformError::NoSuchKey('𝄞'))
        );
    }
}
