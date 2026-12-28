//! The card that belongs to the agent: what was said, questions, the steps of a guide,
//! and a line to type in. It stands above the agent, and is only there while it has
//! something to show. It is left out of what the agent sees.

use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use sky_platform::{Access, PANEL_TITLE};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::time::{sleep, timeout};

use crate::{
    agent::{self, give_keyboard_back, marks},
    keyboard,
    models::blocking,
    orb,
    platform::System,
    preferences::Preferences,
    settings_window, startup,
    voice::{self, Woken},
    windows,
};

pub const LABEL: &str = "panel";
/// The user wants to type.
const TYPE_EVENT: &str = "type";
/// The page draws for exactly this width.
const WIDTH: f64 = 480.0;
const LOWEST: f64 = 40.0;
const HIGHEST: f64 = 600.0;
/// So high it is at least when it asks whether something is allowed.
const WITH_A_QUESTION: f64 = 230.0;

/// How long a system may take to give the card the keyboard that did not ask for
/// it. Windows was seen not to do that at all.
const TIME_TO_GET_IT: Duration =
    Duration::from_millis(if cfg!(target_os = "macos") { 300 } else { 0 });
const LOOK_AGAIN: Duration = Duration::from_millis(20);
/// How long the card stays at most after there is nothing left on it, while the
/// keyboard goes to someone else.
const TIME_TO_LEAVE: Duration = Duration::from_millis(300);

/// How high the page wants it. 0 while there is nothing to show.
static HEIGHT: Mutex<f64> = Mutex::new(0.0);
/// How often the user has asked for the line to type in.
static ASKED_FOR: AtomicU32 = AtomicU32::new(0);
/// The latest word of the page about the height.
static TURN: AtomicU64 = AtomicU64::new(0);

/// Makes the card, hidden until it is needed.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title(PANEL_TITLE)
        .inner_size(WIDTH, LOWEST)
        // The page draws a rounded card, and nothing around it.
        .transparent(true)
        // Without this, some versions of Windows paint it white.
        .no_redirection_bitmap(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        // "Show desktop" puts every window away that can be.
        .minimizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .content_protected(true)
        // A Mac uses up the first click on a window that is not in front, so a
        // button would take two.
        .accept_first_mouse(true)
        .visible(false)
        .build()?;
    Ok(())
}

fn height() -> MutexGuard<'static, f64> {
    HEIGHT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The page has something to show in a moment, and will say how much room it needs.
fn make_high_enough() {
    let mut height = height();
    *height = height.max(LOWEST);
}

/// How large the card is, in units of its page. `None` if it has nothing to show.
pub fn size() -> Option<(f64, f64)> {
    let height = *height();
    (height > 0.0).then_some((WIDTH, height))
}

/// The same for a question whether something is allowed. When the agent looks for its place,
/// the page has not drawn it yet.
pub fn size_to_ask() -> (f64, f64) {
    (WIDTH, height().max(WITH_A_QUESTION))
}

/// Opens the agent with the line to type in, and gives that the keyboard.
pub fn show_to_type(app: &AppHandle) {
    ASKED_FOR.fetch_add(1, Ordering::Relaxed);
    voice::wake(app, Woken::ByHand);
    if let Err(error) = app.emit_to(LABEL, TYPE_EVENT, ()) {
        tracing::error!(%error, "could not open the line to type in");
    }
    make_high_enough();
    settle(app);
    settings_window::show_window(app, LABEL);
    has_changed(app);
}

/// How often the user has wanted to type.
pub fn times_asked() -> u32 {
    ASKED_FOR.load(Ordering::Relaxed)
}

/// What opening the app shows: the agent, or the settings while something is still
/// missing for the first task.
pub fn show_main(app: &AppHandle) {
    if !startup::is_ready_to_open() {
        return;
    }
    if agent::is_set_up(app) {
        voice::wake(app, Woken::ByHand);
    } else {
        settings_window::show(app);
    }
}

/// Shows the card to somebody who has to answer something. They may be typing in their
/// app, or have a menu open there, so it does not take the keyboard.
pub async fn show_beside(app: &AppHandle) {
    make_high_enough();
    settle(app);
    if !is_there(app) {
        appear(app).await;
    }
}

/// Brings the card. What it was for may be over before the window is there: whoever wanted it
/// away then saw nothing to put away, and an empty window would stay in front of the apps.
async fn appear(app: &AppHandle) {
    bring(app).await;
    if size().is_none()
        && let Some(window) = app.get_webview_window(LABEL)
    {
        put_away(app, &window).await;
    }
}

async fn bring(app: &AppHandle) {
    let asked = ASKED_FOR.load(Ordering::Relaxed);
    let in_settings = settings_window::has_the_keyboard(app).await;
    settings_window::show_quietly(app, LABEL);
    has_changed(app);
    // The answer to this comes once the card is there.
    let _ = is_there(app);
    // It came up without the keyboard, and the menu would close.
    if keyboard::belongs_to_a_menu() {
        return;
    }
    // The settings are ours as well, so the keyboard is not given to anyone else. What
    // the user is typing there does not belong into the card.
    if in_settings {
        settings_window::take_the_keyboard(app, settings_window::LABEL);
        return;
    }
    // It should not have the keyboard now, and somebody else should. Nobody knows
    // that of every system, and a Mac takes its time.
    let start = Instant::now();
    loop {
        // By now the user may have asked for it, or it may have nothing to show any more.
        let is_wanted = ASKED_FOR.load(Ordering::Relaxed) != asked;
        if is_wanted
            || size().is_none()
            || give_keyboard_back(app).await
            || start.elapsed() >= TIME_TO_GET_IT
        {
            return;
        }
        sleep(LOOK_AGAIN).await;
    }
}

/// Whether the card can be seen.
pub fn is_there(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

/// Whether the card can be seen, and waits for somebody who may take their time: they are
/// typing in it, or could be, or nothing goes on before they have allowed something.
pub async fn waits_for_them(app: &AppHandle) -> bool {
    is_there(app) && (has_the_keyboard(app).await || asks_to_be_allowed(app).await)
}

async fn has_the_keyboard(app: &AppHandle) -> bool {
    let ours = System::run(app, |platform| platform.apps.ours_in_front());
    // The settings are ours as well.
    ours.await.unwrap_or(false) && !keyboard::is_in(settings_window::LABEL)
}

/// Whether the card asks for the one permission, or for one that the system has to give.
async fn asks_to_be_allowed(app: &AppHandle) -> bool {
    let is_allowed = blocking(app, |models| Ok(Preferences::load(models)?.allowed));
    if !is_allowed.await.unwrap_or(true) {
        // Without a model, it sends them to the settings first.
        return agent::is_set_up(app);
    }
    let is_missing = System::run(app, |platform| {
        let all = platform.permissions.list();
        Ok(all
            .iter()
            .any(|one| one.required && one.access != Access::Granted))
    });
    is_missing.await.unwrap_or(false)
}

/// Puts the card where the agent is, or is on its way to.
pub fn settle(app: &AppHandle) {
    let (Some(window), Some(size)) = (app.get_webview_window(LABEL), size()) else {
        return;
    };
    let Some(there) = orb::place_for_card(app, size) else {
        return;
    };
    if let Err(error) = windows::put(&window, there) {
        tracing::error!(%error, "could not move the card");
    }
}

/// The page tells how high it wants the card, and 0 if it has nothing to show. Two of these
/// that come right after each other may overtake each other, so each has a later `turn`.
#[tauri::command]
pub async fn fit_panel(app: AppHandle, height: f64, turn: u64) {
    if TURN.fetch_max(turn, Ordering::Relaxed) > turn {
        return;
    }
    let wanted = if height > 0.0 {
        height.clamp(LOWEST, HIGHEST)
    } else {
        0.0
    };
    *self::height() = wanted;
    if wanted > 0.0 {
        settle(&app);
        orb::card_has_changed(&app);
        if !is_there(&app) {
            appear(&app).await;
        }
    } else if let Some(window) = app.get_webview_window(LABEL)
        && is_there(&app)
    {
        put_away(&app, &window).await;
    }
}

/// Escape in the card, while no task runs.
#[tauri::command]
pub async fn close_agent(app: AppHandle) {
    voice::go_to_sleep(&app);
}

/// There is nothing to type into any more, although the card may stay. The next key is for
/// the app.
#[tauri::command]
pub async fn leave_line(app: AppHandle) {
    agent::nothing_is_written();
    pass_on_the_keyboard(&app).await;
}

/// Somebody types into the card, scrolls or moves the pointer over it. The page tells this
/// every few seconds at most.
#[tauri::command]
pub async fn touch_card(app: AppHandle) {
    voice::uses_the_card(&app);
}

/// The agent is above everything, so it would cover the settings. During a task it
/// stays.
pub fn make_room(app: &AppHandle) {
    if !agent::is_running(app) {
        voice::go_to_sleep(app);
    }
}

async fn put_away(app: &AppHandle, window: &WebviewWindow) {
    // First, because a system may leave the keyboard with a window that is gone.
    // Whatever the user types next would be lost.
    if timeout(TIME_TO_LEAVE, pass_on_the_keyboard(app))
        .await
        .is_err()
    {
        tracing::warn!("the card was put away before it had passed on the keyboard");
    }
    // There may be something to show by now.
    if size().is_some() {
        return;
    }
    if let Err(error) = window.hide() {
        tracing::error!(%error, "could not put the card away");
    }
    agent::nothing_is_written();
    has_changed(app);
}

/// Gives the keyboard, if one of these windows has it, to the window that the user was in
/// before: the settings, or one of another app.
pub async fn pass_on_the_keyboard(app: &AppHandle) {
    if keyboard::belongs_to_a_menu() {
        return;
    }
    let to_settings = System::run(app, |platform| {
        Ok(platform.apps.ours_in_front()? && platform.apps.ours_is_next()?)
    });
    if settings_window::is_open(app) && to_settings.await.unwrap_or(false) {
        settings_window::take_the_keyboard(app, settings_window::LABEL);
    } else {
        give_keyboard_back(app).await;
    }
}

/// The button that clears the screen stands where the card is not.
fn has_changed(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { marks::settle_button(&app).await });
}
