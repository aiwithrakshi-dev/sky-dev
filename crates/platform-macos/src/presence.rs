//! Tells whether somebody can be in front of the screen.

use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGDisplayIsAsleep, CGSessionCopyCurrentDictionary};
use sky_platform::Presence;

use crate::{ax, capture};

/// Only there while the screen is locked. Apple does not document it.
const LOCKED: &str = "CGSSessionScreenIsLocked";
/// Whether this user has the screen. Another one may be logged in as well.
const HAS_THE_SCREEN: &str = "kCGSSessionOnConsoleKey";

pub struct SystemPresence;

impl Presence for SystemPresence {
    fn is_locked(&self) -> bool {
        let (is_locked, has_the_screen) = session();
        needs_the_password(is_locked, has_the_screen)
    }

    fn is_dark(&self) -> bool {
        asleep().is_some_and(|displays| all_sleep(&displays))
    }
}

/// Works out the answer from what macOS says. `None` is what it does not say.
fn needs_the_password(is_locked: Option<bool>, has_the_screen: Option<bool>) -> bool {
    is_locked == Some(true) || has_the_screen == Some(false)
}

/// Whether nothing can be seen. While all displays sleep, or the lid is closed, macOS often
/// names none at all.
fn all_sleep(displays: &[bool]) -> bool {
    displays.iter().all(|asleep| *asleep)
}

/// Whether the user's session is locked, and whether it has the screen.
fn session() -> (Option<bool>, Option<bool>) {
    let Some(session) = CGSessionCopyCurrentDictionary() else {
        return (None, None);
    };
    // SAFETY: Apple documents a dictionary that has texts as keys.
    let session: CFRetained<CFDictionary<CFString, CFType>> =
        unsafe { CFRetained::cast_unchecked(session) };
    let fact = |name| ax::flag(session.get(&CFString::from_static_str(name)));
    (fact(LOCKED), fact(HAS_THE_SCREEN))
}

/// Of each display in use, whether it sleeps.
fn asleep() -> Option<Vec<bool>> {
    let displays = capture::displays_in_use().ok()?;
    let asleep = displays.iter().map(|display| CGDisplayIsAsleep(*display));
    Some(asleep.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_mac_is_told_from_one_that_is_in_use() {
        for (is_locked, has_the_screen, answer) in [
            (None, Some(true), false),
            (Some(false), Some(true), false),
            (Some(true), Some(true), true),
            (None, Some(false), true),
            // What macOS does not say counts for nothing.
            (None, None, false),
        ] {
            assert_eq!(
                needs_the_password(is_locked, has_the_screen),
                answer,
                "{is_locked:?} {has_the_screen:?}"
            );
        }
    }

    #[test]
    fn it_is_dark_when_no_display_is_awake() {
        let (awake, asleep) = (false, true);
        for (displays, is_dark) in [
            (&[awake][..], false),
            (&[asleep], true),
            (&[asleep, asleep], true),
            // A laptop that is closed, with another display and without one.
            (&[asleep, awake], false),
            (&[], true),
        ] {
            assert_eq!(all_sleep(displays), is_dark, "{displays:?}");
        }
    }

    /// Whether anybody can be there is up to the Mac that runs this. So this only shows that
    /// it can be asked, and what it says.
    #[test]
    fn a_real_mac_can_be_asked() {
        println!("locked, has the screen: {:?}", session());
        println!("displays asleep: {:?}", asleep());
        println!("locked: {}", SystemPresence.is_locked());
        println!("dark: {}", SystemPresence.is_dark());
    }
}
