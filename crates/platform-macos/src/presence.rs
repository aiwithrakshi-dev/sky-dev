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
    fn is_away(&self) -> bool {
        let (is_locked, has_the_screen) = session();
        nobody_can_be_there(is_locked, has_the_screen, asleep().as_deref())
    }
}

/// Works out the answer from what macOS says. `None` is what it does not say.
fn nobody_can_be_there(
    is_locked: Option<bool>,
    has_the_screen: Option<bool>,
    asleep: Option<&[bool]>,
) -> bool {
    // If all of them sleep, or the lid is closed, there may be none in the list.
    let is_dark = asleep.is_some_and(|displays| displays.iter().all(|asleep| *asleep));
    is_locked == Some(true) || has_the_screen == Some(false) || is_dark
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

/// Which of the displays in use sleep.
fn asleep() -> Option<Vec<bool>> {
    let displays = capture::displays_in_use().ok()?;
    let asleep = displays.iter().map(|display| CGDisplayIsAsleep(*display));
    Some(asleep.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_can_be_there_while_it_is_locked_or_dark() {
        let (awake, asleep) = (false, true);
        for (is_locked, has_the_screen, displays, is_away) in [
            (None, Some(true), Some(&[awake][..]), false),
            (Some(false), Some(true), Some(&[awake]), false),
            (Some(true), Some(true), Some(&[awake]), true),
            // Somebody else is logged in as well, and has the screen.
            (None, Some(false), Some(&[awake]), true),
            (None, Some(true), Some(&[asleep]), true),
            (None, Some(true), Some(&[asleep, asleep]), true),
            // A laptop that is closed, with another display and without one.
            (None, Some(true), Some(&[asleep, awake]), false),
            (None, Some(true), Some(&[]), true),
            // What macOS does not say counts for nothing.
            (None, None, None, false),
        ] {
            assert_eq!(
                nobody_can_be_there(is_locked, has_the_screen, displays),
                is_away,
                "{is_locked:?} {has_the_screen:?} {displays:?}"
            );
        }
    }

    /// Whether anybody can be there is up to the Mac that runs this. So this only shows that
    /// it can be asked, and what it says.
    #[test]
    fn a_real_mac_can_be_asked() {
        println!("locked, has the screen: {:?}", session());
        println!("displays asleep: {:?}", asleep());
        println!("away: {}", SystemPresence.is_away());
    }
}
