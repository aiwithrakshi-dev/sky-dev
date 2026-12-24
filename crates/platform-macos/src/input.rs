//! Mouse and keyboard input through CGEvent.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventType, CGKeyCode, CGMouseButton, CGPreflightPostEventAccess, CGScrollEventUnit,
};
use sky_platform::{INPUT_TAG, Input, Key, MouseButton, PlatformError, Point, Result};

use crate::layout;

const ENTER: CGKeyCode = 36;
const TAB: CGKeyCode = 48;
const ACTION: &str = "Mouse and keyboard input";
/// macOS ignores the rest of a longer string.
const LONGEST_STRING: usize = 20;
/// Moving the pointer takes effect a moment later.
const ARRIVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct SystemInput {
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    keys: Vec<CGKeyCode>,
    buttons: Vec<MouseButton>,
}

impl SystemInput {
    fn held(&self) -> MutexGuard<'_, Held> {
        // The list is still right after a panic, and must stay usable so that
        // keys can be released.
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn mouse(&self, kind: CGEventType, button: MouseButton, clicks: u8) -> Result<()> {
        let position = self.pointer()?;
        let event = CGEvent::new_mouse_event(
            source()?.as_deref(),
            kind,
            CGPoint::new(position.x, position.y),
            cg_button(button),
        );
        CGEvent::set_integer_value_field(
            event.as_deref(),
            CGEventField::MouseEventClickState,
            clicks.into(),
        );
        post(event)
    }
}

impl Input for SystemInput {
    fn pointer(&self) -> Result<Point> {
        let event = CGEvent::new(None)
            .ok_or_else(|| PlatformError::system("Finding the pointer", "macOS gave no answer"))?;
        let position = CGEvent::location(Some(&event));
        Ok(Point::new(position.x, position.y))
    }

    fn move_to(&self, to: Point) -> Result<()> {
        let held = self.held().buttons.last().copied();
        let kind = match held {
            None => CGEventType::MouseMoved,
            Some(MouseButton::Left) => CGEventType::LeftMouseDragged,
            Some(MouseButton::Right) => CGEventType::RightMouseDragged,
        };
        post(CGEvent::new_mouse_event(
            source()?.as_deref(),
            kind,
            CGPoint::new(to.x, to.y),
            cg_button(held.unwrap_or(MouseButton::Left)),
        ))?;

        // Clicks happen where the pointer is, so nothing may follow before it
        // is there.
        let start = Instant::now();
        loop {
            let now = self.pointer()?;
            if (now.x - to.x).abs() <= 1.0 && (now.y - to.y).abs() <= 1.0 {
                return Ok(());
            }
            if start.elapsed() > ARRIVAL {
                return Err(PlatformError::system(
                    "Moving the pointer",
                    "it did not get there",
                ));
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn press_button(&self, button: MouseButton) -> Result<()> {
        self.held().buttons.push(button);
        self.mouse(down(button), button, 1)
    }

    fn release_button(&self, button: MouseButton) -> Result<()> {
        self.mouse(up(button), button, 1)?;
        self.held().buttons.retain(|held| *held != button);
        Ok(())
    }

    fn click(&self, button: MouseButton, count: u8) -> Result<()> {
        // Apps read the click number from the event, not from its timing.
        for number in 1..=count {
            self.mouse(down(button), button, number)?;
            self.mouse(up(button), button, number)?;
        }
        Ok(())
    }

    fn scroll(&self, right: i32, down: i32) -> Result<()> {
        // macOS counts up and left as positive.
        post(CGEvent::new_scroll_wheel_event2(
            source()?.as_deref(),
            CGScrollEventUnit::Line,
            2,
            -down * 3,
            -right * 3,
            0,
        ))
    }

    fn press_keys(&self, keys: &[Key]) -> Result<()> {
        let layout = if keys.iter().any(|key| matches!(key, Key::Char(_))) {
            layout::keys()
        } else {
            HashMap::new()
        };
        // Found first, so nothing is left half pressed.
        let codes = keys
            .iter()
            .map(|key| key_code(*key, &layout))
            .collect::<Result<Vec<_>>>()?;
        for (index, code) in codes.iter().enumerate() {
            self.held().keys.push(*code);
            post_key(*code, true, modifiers(&keys[..=index]))?;
        }
        for (index, code) in codes.iter().enumerate().rev() {
            post_key(*code, false, modifiers(&keys[..index]))?;
        }
        self.held().keys.retain(|held| !codes.contains(held));
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<()> {
        let mut units = Vec::new();
        for character in text.chars() {
            let key = match character {
                '\n' => Some(ENTER),
                '\t' => Some(TAB),
                _ => None,
            };
            if key.is_some() || units.len() + character.len_utf16() > LONGEST_STRING {
                post_string(&units)?;
                units.clear();
            }
            match key {
                Some(key) => {
                    post_key(key, true, CGEventFlags(0))?;
                    post_key(key, false, CGEventFlags(0))?;
                }
                None if character == '\r' => {}
                None => units.extend_from_slice(character.encode_utf16(&mut [0; 2])),
            }
        }
        post_string(&units)
    }

    fn release_all(&self) -> Result<()> {
        let held = std::mem::take(&mut *self.held());
        for key in held.keys.iter().rev() {
            post_key(*key, false, CGEventFlags(0))?;
        }
        for button in held.buttons {
            self.mouse(up(button), button, 1)?;
        }
        Ok(())
    }
}

fn source() -> Result<Option<CFRetained<CGEventSource>>> {
    // Without permission macOS drops the events and reports nothing.
    if CGPreflightPostEventAccess() {
        Ok(CGEventSource::new(
            CGEventSourceStateID::CombinedSessionState,
        ))
    } else {
        Err(PlatformError::NotAllowed("use the mouse and keyboard"))
    }
}

fn post(event: Option<CFRetained<CGEvent>>) -> Result<()> {
    let event =
        event.ok_or_else(|| PlatformError::system(ACTION, "macOS could not create the event"))?;
    CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, INPUT_TAG);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    Ok(())
}

fn post_key(key: CGKeyCode, pressed: bool, flags: CGEventFlags) -> Result<()> {
    let event = CGEvent::new_keyboard_event(source()?.as_deref(), key, pressed);
    // Set even when empty, so keys the user holds do not change the result.
    CGEvent::set_flags(event.as_deref(), flags);
    post(event)
}

fn post_string(units: &[u16]) -> Result<()> {
    if units.is_empty() {
        return Ok(());
    }
    for pressed in [true, false] {
        let event = CGEvent::new_keyboard_event(source()?.as_deref(), 0, pressed);
        CGEvent::set_flags(event.as_deref(), CGEventFlags(0));
        // SAFETY: the length passed is the length of `units`.
        unsafe {
            CGEvent::keyboard_set_unicode_string(
                event.as_deref(),
                units.len() as _,
                units.as_ptr(),
            );
        }
        post(event)?;
    }
    Ok(())
}

fn modifiers(keys: &[Key]) -> CGEventFlags {
    let mut flags = CGEventFlags(0);
    for key in keys {
        flags.0 |= match key {
            Key::Control => CGEventFlags::MaskControl.0,
            Key::Shift => CGEventFlags::MaskShift.0,
            Key::Alt => CGEventFlags::MaskAlternate.0,
            Key::Meta => CGEventFlags::MaskCommand.0,
            // Real keyboards say so for these keys, and shortcuts look at it.
            Key::F(_) => CGEventFlags::MaskSecondaryFn.0,
            _ => 0,
        };
    }
    flags
}

fn cg_button(button: MouseButton) -> CGMouseButton {
    match button {
        MouseButton::Left => CGMouseButton::Left,
        MouseButton::Right => CGMouseButton::Right,
    }
}

fn down(button: MouseButton) -> CGEventType {
    match button {
        MouseButton::Left => CGEventType::LeftMouseDown,
        MouseButton::Right => CGEventType::RightMouseDown,
    }
}

fn up(button: MouseButton) -> CGEventType {
    match button {
        MouseButton::Left => CGEventType::LeftMouseUp,
        MouseButton::Right => CGEventType::RightMouseUp,
    }
}

/// `layout` says where the characters are. An American keyboard is assumed for
/// those it does not have.
fn key_code(key: Key, layout: &HashMap<char, CGKeyCode>) -> Result<CGKeyCode> {
    const FUNCTION: [CGKeyCode; 20] = [
        122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
    ];
    let code = match key {
        Key::Control => Some(59),
        Key::Shift => Some(56),
        Key::Alt => Some(58),
        Key::Meta => Some(55),
        Key::Enter => Some(ENTER),
        Key::Tab => Some(TAB),
        Key::Escape => Some(53),
        Key::Space => Some(49),
        Key::Backspace => Some(51),
        Key::Delete => Some(117),
        Key::Up => Some(126),
        Key::Down => Some(125),
        Key::Left => Some(123),
        Key::Right => Some(124),
        Key::Home => Some(115),
        Key::End => Some(119),
        Key::PageUp => Some(116),
        Key::PageDown => Some(121),
        Key::F(number) => usize::from(number)
            .checked_sub(1)
            .and_then(|index| FUNCTION.get(index).copied()),
        Key::Char(character) => layout
            .get(&character)
            .copied()
            .or_else(|| american(character)),
    };
    code.ok_or(PlatformError::NoSuchKey(match key {
        Key::Char(character) => character,
        _ => '?',
    }))
}

fn american(character: char) -> Option<CGKeyCode> {
    const LETTERS: [CGKeyCode; 26] = [
        0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16,
        6,
    ];
    const DIGITS: [CGKeyCode; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    match character {
        'a'..='z' => Some(LETTERS[character as usize - 'a' as usize]),
        '0'..='9' => Some(DIGITS[character as usize - '0' as usize]),
        '=' | '+' => Some(24),
        '-' => Some(27),
        ']' => Some(30),
        '[' => Some(33),
        '\'' => Some(39),
        ';' => Some(41),
        '\\' => Some(42),
        ',' => Some(43),
        '/' => Some(44),
        '.' => Some(47),
        '`' => Some(50),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_right_numbers() {
        for (key, code) in [
            (Key::Char('a'), 0),
            (Key::Char('c'), 8),
            (Key::Char('v'), 9),
            (Key::Char('z'), 6),
            (Key::Char('0'), 29),
            (Key::Char('9'), 25),
            (Key::F(1), 122),
            (Key::F(20), 90),
        ] {
            assert_eq!(key_code(key, &HashMap::new()), Ok(code), "{key:?}");
        }
        assert_eq!(
            key_code(Key::Char('é'), &HashMap::new()),
            Err(PlatformError::NoSuchKey('é'))
        );
    }

    #[test]
    fn the_keyboard_layout_decides() {
        // On a German keyboard, Z and Y are swapped.
        let german = HashMap::from([('z', 16), ('y', 6), ('ü', 33)]);
        assert_eq!(key_code(Key::Char('z'), &german), Ok(16));
        assert_eq!(key_code(Key::Char('ü'), &german), Ok(33));
        assert_eq!(key_code(Key::Char('a'), &german), Ok(0));
    }
}
