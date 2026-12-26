//! Which apps Sky-Dev may see. The user decides, for everything that looks.

use std::sync::{PoisonError, RwLock};

use crate::{app_name, is_password_manager};

/// What stands in for the name of an app that the user keeps to themselves.
pub const HIDDEN: &str = "(hidden)";

/// Show the messages of every app, and nobody can tell from outside which app one
/// is from. In order: Windows and macOS.
const MESSAGES: &[&str] = &["ShellExperienceHost", "NotificationCenter"];

/// What the user has chosen in the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sight {
    /// These are never seen. Password managers are left out as well.
    pub hidden: Vec<String>,
    /// Private mode: nothing but this app is seen.
    pub only: Option<String>,
}

static SIGHT: RwLock<Sight> = RwLock::new(Sight {
    hidden: Vec::new(),
    only: None,
});

/// Holds from the next look on.
pub fn set_sight(sight: Sight) {
    *SIGHT.write().unwrap_or_else(PoisonError::into_inner) = sight;
}

/// Whether an app must not be seen, read or used. An empty name is one that the
/// system did not tell.
#[must_use]
pub fn is_hidden(app: &str) -> bool {
    is_hidden_by_names(&[app])
}

/// The same for an app that has several names: the one on the disk, and the one
/// in the user's language.
#[must_use]
pub fn is_hidden_by_names(names: &[&str]) -> bool {
    let sight = SIGHT.read().unwrap_or_else(PoisonError::into_inner);
    sight.hides(names)
}

/// Whether private mode is on: then everything that belongs to no app is black.
#[must_use]
pub fn sees_one_app() -> bool {
    let sight = SIGHT.read().unwrap_or_else(PoisonError::into_inner);
    sight.only.is_some()
}

impl Sight {
    fn hides(&self, names: &[&str]) -> bool {
        let is_called = |known: &str| names.iter().any(|name| is_same(name, known));
        names.iter().any(|name| is_password_manager(name))
            || self.hidden.iter().any(|app| is_called(app))
            || !self.hidden.is_empty() && MESSAGES.iter().any(|shows| is_called(shows))
            || self.only.as_ref().is_some_and(|only| !is_called(only))
    }
}

/// Whether two names are for what people call one app, whatever they have between
/// the words.
fn is_same(one: &str, other: &str) -> bool {
    let plain = |name: &str| -> String {
        let name = app_name(name.trim());
        let letters = name.chars().filter(|character| character.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let one = plain(one);
    !one.is_empty() && one == plain(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_decides_what_is_seen() {
        let everything = Sight::default();
        assert!(!everything.hides(&["WINWORD"]));
        // Whatever they choose.
        assert!(everything.hides(&["1Password"]));

        let chats = Sight {
            hidden: vec!["WhatsApp".into(), "ms-teams".into()],
            only: None,
        };
        for (app, is_hidden) in [
            ("whatsapp", true),
            ("ms-teams", true),
            ("WhatsApp Web", false),
            ("chrome", false),
            ("", false),
            // A message may be from one of them.
            ("ShellExperienceHost", true),
        ] {
            assert_eq!(chats.hides(&[app]), is_hidden, "{app}");
        }
        assert!(!everything.hides(&["ShellExperienceHost"]));
        // The old and the new one, and what somebody may have typed.
        for (known, app) in [
            ("OUTLOOK", "olk"),
            ("olk", "OUTLOOK"),
            ("ms-teams", "Teams"),
            ("word", "WINWORD"),
        ] {
            let mail = Sight {
                hidden: vec![known.into()],
                only: None,
            };
            assert!(mail.hides(&[app]), "{app}");
        }

        let private = Sight {
            hidden: vec!["WhatsApp".into()],
            only: Some("Calculator".into()),
        };
        // A Mac says the name in the user's language as well.
        assert!(!private.hides(&["Rechner", "Calculator"]));
        for app in ["chrome", "WhatsApp", "KeePassXC", ""] {
            assert!(private.hides(&[app]), "{app}");
        }
        // Nobody can look into a password manager by choosing nothing else.
        let only = Sight {
            hidden: Vec::new(),
            only: Some("Bitwarden".into()),
        };
        assert!(only.hides(&["Bitwarden"]));
    }
}
