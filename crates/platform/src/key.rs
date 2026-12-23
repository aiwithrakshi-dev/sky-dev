use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Control,
    Shift,
    Alt,
    /// Command on macOS, the Windows key on Windows.
    Meta,
    Enter,
    Tab,
    Escape,
    Space,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    /// F1 to F20.
    F(u8),
    /// The key that types this character, in lower case.
    Char(char),
}

impl Key {
    #[must_use]
    pub const fn is_modifier(self) -> bool {
        matches!(self, Self::Control | Self::Shift | Self::Alt | Self::Meta)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("no keys were given")]
    Empty,
    #[error("“{0}” is not a key Sky-Dev knows")]
    Unknown(String),
}

/// Reads keys written like `ctrl+shift+t`. The plus key itself is `plus`.
pub fn parse_keys(text: &str) -> Result<Vec<Key>, KeyError> {
    if text.trim().is_empty() {
        return Err(KeyError::Empty);
    }
    text.split('+').map(|name| parse_key(name.trim())).collect()
}

fn parse_key(name: &str) -> Result<Key, KeyError> {
    let name = name.to_lowercase();
    Ok(match name.as_str() {
        "ctrl" | "control" => Key::Control,
        "shift" => Key::Shift,
        "alt" | "option" | "opt" => Key::Alt,
        "cmd" | "command" | "meta" | "super" | "win" | "windows" => Key::Meta,
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "esc" | "escape" => Key::Escape,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "plus" => Key::Char('+'),
        _ => {
            let mut characters = name.chars();
            match (characters.next(), characters.as_str()) {
                (Some(character), "") if !character.is_whitespace() => Key::Char(character),
                (Some('f'), number) => match number.parse() {
                    Ok(number @ 1..=20) => Key::F(number),
                    _ => return Err(KeyError::Unknown(name)),
                },
                _ => return Err(KeyError::Unknown(name)),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_combinations_are_read() {
        let cases: [(&str, &[Key]); 9] = [
            ("ctrl+shift+t", &[Key::Control, Key::Shift, Key::Char('t')]),
            ("Cmd + C", &[Key::Meta, Key::Char('c')]),
            ("return", &[Key::Enter]),
            ("f", &[Key::Char('f')]),
            ("F1", &[Key::F(1)]),
            ("alt+f20", &[Key::Alt, Key::F(20)]),
            ("ctrl+plus", &[Key::Control, Key::Char('+')]),
            ("é", &[Key::Char('é')]),
            ("PgDn", &[Key::PageDown]),
        ];
        for (text, expected) in cases {
            assert_eq!(parse_keys(text).as_deref(), Ok(expected), "{text}");
        }
    }

    #[test]
    fn nonsense_is_refused() {
        for text in [
            "", "  ", "ctrl+", "ctrl++", "f0", "f21", "hello", "ctrl+ +a",
        ] {
            assert!(parse_keys(text).is_err(), "{text:?}");
        }
    }
}
