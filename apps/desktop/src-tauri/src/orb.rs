//! The round agent, in a small window of its own. It sleeps in the corner, comes to the
//! middle to talk with the user, and works from the corner again. What it looks like is
//! up to its page. What a click does is decided here.

use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use sky_platform::{ORB_TITLE, Rect};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tokio::time::sleep;

use crate::{
    agent::{
        self, marks,
        view::{self, Click, View},
    },
    keyboard, overlay, panel,
    places::{Flight, Moment, Place, Room, Seat, room_of},
    platform::System,
    settings_window, tray,
    voice::{self, VoiceView, Woken},
    windows,
};

pub const LABEL: &str = "orb";
/// The page changes the size of what it draws while the window flies.
const SIZE_EVENT: &str = "orb-size";
/// A window that is put away goes on drawing for nobody, unless it is told.
const SEEN_EVENT: &str = "orb-seen";
const FLIGHT: Duration = Duration::from_millis(333);
/// What was chosen in a menu is told a moment after the menu has closed.
const TIME_TO_CHOOSE: Duration = Duration::from_millis(150);
/// More often than most displays show a new picture.
const PICTURE: Duration = Duration::from_millis(7);

/// Counts how often the agent was told where to be. Only the last one matters.
static TURN: AtomicU64 = AtomicU64::new(0);
/// Held while it moves.
static MOVING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Default)]
pub struct Orb(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// Where it is, or is on its way to.
    seat: Seat,
    /// The corner that it works from, and sleeps in.
    corner: Seat,
    /// Where the user wants it while they talk.
    place: Place,
    /// The display that it is on.
    room: Option<Room>,
    is_shown: bool,
    /// How large its window is right now, and how large the page draws it. They differ
    /// while it flies.
    is_large: bool,
    is_drawn_large: bool,
    /// The user has set up their system so that nothing moves by itself.
    is_still: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
struct Size {
    big: bool,
    ms: u64,
}

fn lock(app: &AppHandle) -> MutexGuard<'_, Inner> {
    app.state::<Orb>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Makes the agent. It appears with the first [`settle`].
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let side = Seat::Right.side();
    overlay::drawn_on(app, LABEL.to_owned(), ORB_TITLE)?
        .inner_size(side, side)
        // Windows makes small windows wider than they should be otherwise, and the
        // rest of them would take clicks as well.
        .min_inner_size(side, side)
        // A Mac uses up the first click on a window that is not in front.
        .accept_first_mouse(true)
        .visible(false)
        .build()?;
    Ok(())
}

/// Where the user wants it from now on.
pub fn use_place(app: &AppHandle, place: Place) {
    let is_new = {
        let mut inner = lock(app);
        std::mem::replace(&mut inner.place, place) != place
    };
    if is_new {
        settle(app);
    }
}

/// Brings the agent to where it belongs now, and its card with it. Returns at once.
pub fn settle(app: &AppHandle) {
    let turn = TURN.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _moving = MOVING.lock().await;
        if let Err(error) = go(&app, turn).await {
            tracing::error!(%error, "could not move the agent");
        }
    });
}

/// Nothing tells when a display is connected, taken away or set up differently. Call
/// this now and then.
pub fn look_after(app: &AppHandle) {
    if MOVING.try_lock().is_err() {
        return;
    }
    let (is_shown, seat, room) = {
        let inner = lock(app);
        (inner.is_shown, inner.seat, inner.room)
    };
    let Some(window) = app.get_webview_window(LABEL).filter(|_| is_shown) else {
        return;
    };
    let is_in_place = room.is_some_and(|room| {
        windows::rooms(&window).is_ok_and(|rooms| rooms.contains(&room))
            && windows::area(&window).is_ok_and(|area| is_near(area, seat.agent(room)))
    });
    if !is_in_place {
        settle(app);
    }
}

/// Whether two places are the same but for rounding.
fn is_near(one: Rect, other: Rect) -> bool {
    let is_same = |one: f64, other: f64| (one - other).abs() < 2.0;
    is_same(one.x, other.x) && is_same(one.y, other.y)
}

/// Where the agent should be. `None` if it is not to be seen.
fn wanted(app: &AppHandle) -> Option<Seat> {
    let (is_awake, shows_asleep) = voice::is_seen(app);
    let (works, is_up_to_them) = view::read(app, |view| (view.is_at_work(), view.is_up_to_them()));
    let explains = marks::are_left(app);
    let mut inner = lock(app);
    let now = Moment {
        works,
        is_up_to_them,
        explains,
        is_awake,
        shows_asleep,
        place: inner.place,
    };
    inner.corner = now.corner(inner.corner);
    now.seat(inner.corner)
}

async fn go(app: &AppHandle, turn: u64) -> tauri::Result<()> {
    let is_newest = || TURN.load(Ordering::Relaxed) == turn;
    let Some(window) = app.get_webview_window(LABEL).filter(|_| is_newest()) else {
        return Ok(());
    };
    let Some(seat) = wanted(app) else {
        return leave(app, &window);
    };
    let (before, was_shown, is_still) = {
        let inner = lock(app);
        (inner.seat, inner.is_shown, inner.is_still)
    };
    let rooms = windows::rooms(&window)?;
    let comes_to_talk = seat.is_large() && !(was_shown && before.is_large());
    let here = if comes_to_talk {
        pointer_room(app, &rooms).await
    } else {
        lock(app).room.filter(|room| rooms.contains(room))
    };
    let here = here
        .or_else(|| room_of(windows::area(&window).ok()?, &rooms))
        .or_else(|| rooms.first().copied());
    let Some(here) = here else {
        // There is no display while they sleep.
        return Ok(());
    };
    let seat = beside_what_is_asked_about(app, seat, here);
    let there = seat.agent(here);
    {
        let mut inner = lock(app);
        inner.seat = seat;
        inner.room = Some(here);
    }
    // Its card is there first, and does not have to run after it.
    panel::settle(app);
    if !was_shown {
        appear(app, &window, here)?;
    }
    // The small button does not stand where it lands.
    marks::move_button(app);

    let from = windows::area(&window)?;
    let is_large = seat.is_large();
    // The last flight may not have come to its end.
    let (was_large, was_drawn_large) = {
        let inner = lock(app);
        (inner.is_large, inner.is_drawn_large)
    };
    if is_near(from, there) && was_large == is_large && was_drawn_large == is_large {
        return Ok(());
    }
    let time = if is_still { Duration::ZERO } else { FLIGHT };
    // The page draws the same picture before and after.
    if is_large && !was_large {
        windows::put(&window, seat.grown(from, &rooms, here))?;
        lock(app).is_large = true;
    }
    if was_drawn_large != is_large {
        lock(app).is_drawn_large = is_large;
        tell(
            app,
            SIZE_EVENT,
            Size {
                big: is_large,
                ms: time.as_millis() as u64,
            },
        );
    }
    let flight = Flight {
        from,
        to: there,
        time,
    };
    let start = Instant::now();
    loop {
        let passed = start.elapsed();
        windows::move_to(&window, flight.at(passed))?;
        if passed >= time {
            break;
        }
        // Whatever comes next begins from here.
        if !is_newest() {
            return Ok(());
        }
        sleep(PICTURE).await;
    }
    // Exactly there, with the size for that display.
    windows::put(&window, there)?;
    lock(app).is_large = is_large;
    Ok(())
}

/// Shows the agent where it comes from: small, in its corner.
fn appear(app: &AppHandle, window: &WebviewWindow, room: Room) -> tauri::Result<()> {
    let corner = lock(app).corner;
    windows::put(window, corner.agent(room))?;
    tell(app, SIZE_EVENT, Size { big: false, ms: 0 });
    tell(app, SEEN_EVENT, true);
    settings_window::show_quietly(app, LABEL);
    let mut inner = lock(app);
    inner.is_shown = true;
    inner.is_large = false;
    inner.is_drawn_large = false;
    Ok(())
}

fn leave(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    window.hide()?;
    tell(app, SEEN_EVENT, false);
    lock(app).is_shown = false;
    Ok(())
}

/// The display that the user is on.
async fn pointer_room(app: &AppHandle, rooms: &[Room]) -> Option<Room> {
    let pointer = System::run(app, |platform| platform.input.pointer())
        .await
        .ok()?;
    rooms
        .iter()
        .copied()
        // The taskbar and the menu bar belong to none of them.
        .min_by(|one, other| {
            let off = |room: &Room| distance(room.area, (pointer.x, pointer.y));
            off(one).total_cmp(&off(other))
        })
}

/// How far a point is outside of a place.
fn distance(area: Rect, (x, y): (f64, f64)) -> f64 {
    let off = |at: f64, start: f64, length: f64| (start - at).max(at - start - length).max(0.0);
    off(x, area.x, area.width).hypot(off(y, area.y, area.height))
}

/// Whoever has to allow something wants to see what it is. Nothing else that was marked matters
/// to whoever it talks with: that step is over.
fn beside_what_is_asked_about(app: &AppHandle, seat: Seat, room: Room) -> Seat {
    let asks = view::read(app, |view| {
        let question = view.question();
        question.is_some_and(|question| question.permission.is_some())
    });
    if asks && seat.is_large() {
        seat.clear_of(&marks::areas(app), Some(panel::size_to_ask()), room)
    } else {
        seat
    }
}

/// The card has another height now, and may cover what it asks about.
pub fn card_has_changed(app: &AppHandle) {
    let (seat, room) = {
        let inner = lock(app);
        (inner.seat, inner.room.filter(|_| inner.is_shown))
    };
    if room.is_some_and(|room| beside_what_is_asked_about(app, seat, room) != seat) {
        settle(app);
    }
}

/// Where a card of this size belongs. `None` before the agent has appeared.
pub fn place_for_card(app: &AppHandle, size: (f64, f64)) -> Option<Rect> {
    let inner = lock(app);
    Some(inner.seat.card(size, inner.room?))
}

/// Where the agent and its card are right now, if they can be seen.
fn areas(app: &AppHandle) -> impl Iterator<Item = Rect> {
    let seen = |label: &str| {
        let window = app.get_webview_window(label)?;
        let is_seen = window.is_visible().unwrap_or(false);
        is_seen.then(|| windows::area(&window).ok())?
    };
    [seen(LABEL), seen(panel::LABEL)].into_iter().flatten()
}

/// The same, and the place that the agent is on its way to.
pub fn taken(app: &AppHandle) -> Vec<Rect> {
    let lands = {
        let inner = lock(app);
        let room = inner.room.filter(|_| inner.is_shown);
        room.map(|room| inner.seat.agent(room))
    };
    areas(app).chain(lands).collect()
}

/// The part of the screen that the agent and its card take up. `None` while neither can
/// be seen.
pub fn area(app: &AppHandle) -> Option<Rect> {
    areas(app).reduce(|one, other| {
        let (x, y) = (one.x.min(other.x), one.y.min(other.y));
        let right = (one.x + one.width).max(other.x + other.width);
        let bottom = (one.y + one.height).max(other.y + other.height);
        Rect::new(x, y, right - x, bottom - y)
    })
}

/// Goes to the other corner if the agent or its card covers what the user has to see,
/// which is in screen units. The last of it is what they are to use. Stays while the
/// pointer is on it: then it is about to be used. Returns whether it goes.
pub async fn make_way(app: &AppHandle, seen: &[Rect]) -> bool {
    let (seat, room) = {
        let inner = lock(app);
        match inner.room {
            Some(room) if inner.is_shown => (inner.seat, room),
            _ => return false,
        }
    };
    let better = seat.clear_of(seen, panel::size(), room);
    if better == seat {
        return false;
    }
    let pointer = System::run(app, |platform| platform.input.pointer()).await;
    let is_used = pointer.is_ok_and(|pointer| area(app).is_some_and(|ours| ours.contains(pointer)));
    if is_used {
        return false;
    }
    lock(app).corner = better;
    settle(app);
    true
}

fn tell<T: Serialize + Clone>(app: &AppHandle, event: &str, what: T) {
    if let Err(error) = app.emit_to(LABEL, event, what) {
        tracing::error!(%error, event, "could not tell the agent's page");
    }
}

/// What the agent shows.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrbStatus {
    name: String,
    big: bool,
    voice: VoiceView,
    task: View,
}

/// `still` says that the user wants nothing to move by itself, which only a page knows.
#[tauri::command]
pub async fn orb_status(app: AppHandle, still: bool) -> OrbStatus {
    let big = {
        let mut inner = lock(&app);
        inner.is_still = still;
        inner.is_drawn_large
    };
    OrbStatus {
        name: voice::short_name(&app),
        big,
        voice: voice::view(&app),
        task: view::read(&app, View::clone),
    }
}

/// The one thing that makes sense at this moment. The page says beforehand what that is,
/// see pose.ts.
#[tauri::command]
pub async fn click_orb(app: AppHandle) {
    let ours = keyboard::before_the_click();
    // A task first: it can do without a microphone, but nobody else can hold it.
    if let Some(click) = view::read(&app, View::after_a_click) {
        match click {
            Click::Pauses => agent::pause(&app),
            Click::GoesOn => agent::go_on(&app),
            Click::IsDone => agent::did_it(&app, Instant::now()),
        }
    } else if voice::has_problem(&app) {
        voice::listen_again(&app);
    } else if !voice::hush(&app) {
        if voice::is_seen(&app).0 {
            voice::go_to_sleep(&app);
        } else {
            voice::wake(&app, Woken::ByHand);
        }
    }
    keyboard::goes_back(&app, ours).await;
}

/// What else there is, in a menu of the system.
#[tauri::command]
pub async fn open_orb_menu(app: AppHandle, window: WebviewWindow) {
    let ours = keyboard::before_the_click();
    let wants_keyboard = || (panel::times_asked(), settings_window::times_asked());
    let (before, chosen) = (wants_keyboard(), tray::times_chosen());
    let is_open = keyboard::MenuIsOpen::now();
    // Returns when the menu is closed again.
    let opened = tray::agent_menu(&app).and_then(|menu| window.popup_menu(&menu));
    drop(is_open);
    if let Err(error) = opened {
        tracing::error!(%error, "could not open the menu of the agent");
    }
    // Windows gives the keyboard to whoever opens a menu. What was chosen may want it.
    sleep(TIME_TO_CHOOSE).await;
    if wants_keyboard() != before {
        return;
    }
    // On Windows, a click elsewhere closes the menu, and says where the keyboard belongs.
    if cfg!(windows) && tray::times_chosen() == chosen && !keyboard::is_with_the_agent(&app).await {
        return;
    }
    keyboard::goes_back(&app, ours).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_display_is_the_users() {
        let area = Rect::new(0.0, 0.0, 1920.0, 1040.0);
        for (point, off) in [
            ((100.0, 100.0), 0.0),
            // On the taskbar.
            ((100.0, 1060.0), 20.0),
            ((-3.0, 1044.0), 5.0),
            ((2020.0, 500.0), 100.0),
        ] {
            assert_eq!(distance(area, point), off, "{point:?}");
        }
    }

    #[test]
    fn a_place_is_the_same_but_for_rounding() {
        let place = Rect::new(100.0, 200.0, 72.0, 72.0);
        assert!(is_near(place, Rect::new(100.5, 199.0, 72.0, 72.0)));
        assert!(!is_near(place, Rect::new(103.0, 200.0, 72.0, 72.0)));
    }
}
