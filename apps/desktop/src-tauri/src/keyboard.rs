//! Which of Sky-Dev's own windows has the keyboard, and who had it before a click on
//! something that is not for typing: the round agent, its menu, or the icon next to the
//! clock. The next key is for them.

use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tauri::{AppHandle, Window, WindowEvent};

use crate::{agent::give_keyboard_back, panel, platform::System, settings_window};

/// From the moment in which the mouse button goes down until Sky-Dev hears of the click.
const CLICK: Duration = Duration::from_secs(1);

static LAST: Mutex<Option<Stay>> = Mutex::new(None);
/// The menu of the agent is open.
static HAS_MENU: AtomicBool = AtomicBool::new(false);

/// The menu of the agent is open for as long as somebody keeps this. Windows closes a
/// menu as soon as another window gets the keyboard, and a click on it is lost then. So
/// nothing that Sky-Dev does by itself may move the keyboard meanwhile: a card that comes
/// or goes, or the next step of a guide. Whoever has opened the menu gives it back.
pub struct MenuIsOpen(());

impl MenuIsOpen {
    pub fn now() -> Self {
        HAS_MENU.store(true, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for MenuIsOpen {
    fn drop(&mut self) {
        HAS_MENU.store(false, Ordering::SeqCst);
    }
}

/// Whether the keyboard has to stay where it is.
pub fn belongs_to_a_menu() -> bool {
    HAS_MENU.load(Ordering::SeqCst)
}

/// The last one of our windows that had the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stay {
    /// The label of the window.
    window: String,
    since: Instant,
    /// `None` while the keyboard is still there.
    until: Option<Instant>,
}

impl Stay {
    /// Whether it was there when a click began that is over now.
    fn was_before_a_click(&self, now: Instant) -> bool {
        let is_part_of_it = |at: Instant| now.saturating_duration_since(at) < CLICK;
        !is_part_of_it(self.since) && self.until.is_none_or(is_part_of_it)
    }
}

/// The same after one of our windows has got the keyboard, or has lost it.
fn moved(last: Option<Stay>, window: &str, is_here: bool, now: Instant) -> Option<Stay> {
    match last {
        Some(stay) if stay.window == window && stay.until.is_none() => Some(Stay {
            until: (!is_here).then_some(now),
            ..stay
        }),
        _ if is_here => Some(Stay {
            window: window.to_owned(),
            since: now,
            until: None,
        }),
        // The one that has it now may have told so first.
        last => last,
    }
}

fn last() -> MutexGuard<'static, Option<Stay>> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Follows the keyboard through the windows that can have it. The window library tells
/// this of each of them.
pub fn follow(window: &Window, event: &WindowEvent) {
    let WindowEvent::Focused(is_here) = event else {
        return;
    };
    let label = window.label();
    if [panel::LABEL, settings_window::LABEL].contains(&label) {
        let mut last = last();
        *last = moved(last.take(), label, *is_here, Instant::now());
    }
}

/// Whether this one of our windows has the keyboard, as far as the window library tells.
pub fn is_in(label: &str) -> bool {
    let last = last();
    last.as_ref()
        .is_some_and(|stay| stay.window == label && stay.until.is_none())
}

/// Whether one of our windows is in front that nobody types into: the agent, whose menu was
/// open.
pub async fn is_with_the_agent(app: &AppHandle) -> bool {
    let types = [panel::LABEL, settings_window::LABEL]
        .into_iter()
        .any(is_in);
    let in_front = System::run(app, |platform| platform.apps.ours_in_front());
    !types && in_front.await.unwrap_or(false)
}

/// Which one of our windows the user was in before the click that they have just made.
/// `None` if they were in another app.
pub fn before_the_click() -> Option<String> {
    let last = last();
    let stay = last.as_ref()?;
    stay.was_before_a_click(Instant::now())
        .then(|| stay.window.clone())
}

/// Whether there is still something to type into.
fn is_there(app: &AppHandle, label: &str) -> bool {
    match label {
        panel::LABEL => panel::is_there(app) && panel::size().is_some(),
        _ => settings_window::is_open(app),
    }
}

/// After a click on a window that never has the keyboard, or on something in its menu.
/// `ours` is what [`before_the_click`] has said.
pub async fn goes_back(app: &AppHandle, ours: Option<String>) {
    match ours.filter(|label| is_there(app, label)) {
        // Nobody has taken it away.
        Some(label) if is_in(&label) => {}
        Some(label) => settings_window::take_the_keyboard(app, &label),
        // A Mac brings Sky-Dev to the front for every click on one of its windows, and
        // the settings may come with it. But the user was somewhere else.
        None if cfg!(target_os = "macos") => {
            give_keyboard_back(app).await;
        }
        None => panel::pass_on_the_keyboard(app).await,
    }
}

/// After a click on the icon next to the clock, which gives the keyboard to the taskbar of
/// Windows.
pub async fn leaves_the_taskbar(app: &AppHandle) {
    let mut ours = before_the_click().filter(|label| is_there(app, label));
    if ours.is_none() && settings_window::is_open(app) {
        // They may have looked for the icon for a while.
        let is_next = System::run(app, |platform| platform.apps.ours_is_next()).await;
        ours = is_next
            .unwrap_or(false)
            .then(|| settings_window::LABEL.to_owned());
    }
    if let Some(label) = ours {
        settings_window::take_the_keyboard(app, &label);
        return;
    }
    let left = System::run(app, |platform| match platform.apps.behind_ours()? {
        Some(window) => platform.apps.bring_to_front(window.id),
        None => Ok(()),
    });
    if let Err(error) = left.await {
        tracing::warn!(%error, "the taskbar has kept the keyboard");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_keeps_the_keyboard_until_it_is_closed() {
        assert!(!belongs_to_a_menu());
        {
            let _menu = MenuIsOpen::now();
            assert!(belongs_to_a_menu());
        }
        assert!(!belongs_to_a_menu());
    }

    #[test]
    fn whoever_had_the_keyboard_before_a_click_is_known() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let (card, settings) = (panel::LABEL, settings_window::LABEL);
        // What the windows have told, and when. The click is over after ten seconds.
        for (name, told, before) in [
            ("nobody ever had it", vec![], None),
            ("in the settings", vec![(settings, true, 0)], Some(settings)),
            (
                "the click has taken it from the line",
                vec![(card, true, 0), (card, false, 9900)],
                Some(card),
            ),
            (
                "they have left long since",
                vec![(card, true, 0), (card, false, 5000)],
                None,
            ),
            // On a Mac, the click has brought Sky-Dev to the front.
            ("the click has brought it", vec![(card, true, 9900)], None),
            (
                "from one to the other",
                vec![
                    (settings, true, 0),
                    (settings, false, 4990),
                    (card, true, 5000),
                ],
                Some(card),
            ),
            (
                "the same, told the other way round",
                vec![
                    (settings, true, 0),
                    (card, true, 5000),
                    (settings, false, 5010),
                ],
                Some(card),
            ),
            (
                "told twice",
                vec![(card, true, 0), (card, true, 9900)],
                Some(card),
            ),
        ] {
            let last = told.into_iter().fold(None, |last, (window, is_here, ms)| {
                moved(last, window, is_here, at(ms))
            });
            let last = last.filter(|stay| stay.was_before_a_click(at(10_000)));
            assert_eq!(last.map(|stay| stay.window).as_deref(), before, "{name}");
        }
    }
}
