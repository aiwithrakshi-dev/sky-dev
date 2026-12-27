//! Draws on the screen: where a step happens, and what is pointed out. What is
//! left of an answer goes away as soon as the user works on.

use std::{
    mem,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use sky_core::{Glance, StepReport};
use sky_platform::{
    Apps, Element, MARKS_TITLE, PlatformError, Point, Rect, UserEvent, UserInput, Watching,
    WindowContents, WindowId,
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tokio::time::sleep;

use super::{
    drawing::{Besides, Drawing, Drawings, Page, Status},
    view,
};
use crate::{
    orb,
    overlay::{self, Area, Displays},
    panel, places,
    platform::System,
    preferences::ModeName,
    voice,
};

const EVENT: &str = "drawing";
/// Whether something lies over a control is asked this seldom, because it takes
/// longer than asking where the control is.
const TICKS_TO_LOOK_CLOSELY: u32 = 3;
/// Nothing tells when a display is connected.
const TICKS_TO_COUNT_DISPLAYS: u32 = 8;
/// How often what is left after a task is moved to where its controls are.
const FOLLOW: Duration = Duration::from_millis(300);
/// How long it stays if nobody does anything.
const MOST_TIME_LEFT: Duration = Duration::from_secs(2 * 60);
/// The keys of a shortcut go down one after the other, all of them within this.
const TIME_FOR_ALL_KEYS: Duration = Duration::from_secs(1);

/// The button that takes everything off the screen, with room for its shadow,
/// in the units of its page.
const BUTTON: (f64, f64) = (408.0, 64.0);
/// Between the button and the end of the display.
const MARGIN: f64 = 12.0;
/// Every button's label begins with this. The page finds out from it.
const BUTTON_LABEL: &str = "marks-";
static BUTTONS: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
pub struct Marks(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// Goes up with every task. What belongs to an earlier one is dropped.
    turn: u64,
    mode: ModeName,
    drawings: Drawings,
    /// Marked controls that something lies over.
    covered: Vec<u32>,
    /// The window in front, if it lies over everything that is drawn, and where
    /// it says that it is.
    on_top: Option<(WindowId, Option<Rect>)>,
    /// The window that was looked at last, and where in it the controls are. The
    /// Start menu says that it is as large as the display.
    looked_at: Option<(WindowId, Rect)>,
    /// Whether what was drawn last stays long enough for its control to move.
    is_followed: bool,
    canvases: Vec<Canvas>,
    displays: Displays,
    /// Where the pointer was when something was last drawn. The user is on that
    /// display, if the agent does not tell.
    pointer: Option<Point>,
    ticks: u32,
    /// Set once the task is over.
    left: Option<Left>,
    /// The button that clears the screen, and where it is, in screen units.
    button: Option<(WebviewWindow, Rect)>,
    /// When a key in another app took away what was left of an answer.
    taken_by_key: Option<Instant>,
}

impl Inner {
    /// Whether there is something to clear, and nothing else to clear it with.
    fn wants_button(&self, card_is_there: bool) -> bool {
        let guides = self.mode == ModeName::Guide && !self.canvases.is_empty();
        self.left.is_some() || guides && !card_is_there && self.drawings.can_be_cleared(self.mode)
    }

    /// Where the window is that lies over everything drawn, if there is one.
    fn on_top(&self) -> Option<Option<Rect>> {
        let (on_top, area) = self.on_top?;
        // With the first letter, the search takes the place of the Start menu, and
        // nobody has looked at that one yet.
        let looked_at = self.looked_at.filter(|(window, _)| *window == on_top);
        Some(looked_at.map(|(_, area)| area).or(area))
    }

    /// On the display that has something on it, or else on the user's.
    fn canvas(&self) -> Option<&Canvas> {
        let is_theirs = |canvas: &&Canvas| self.pointer.is_some_and(|at| canvas.page.shows(at));
        self.canvases
            .iter()
            .find(|canvas| canvas.shown.shows_something())
            .or_else(|| self.canvases.iter().find(is_theirs))
            .or(self.canvases.first())
    }
}

/// The overlay of one display.
struct Canvas {
    window: WebviewWindow,
    page: Page,
    /// What it shows already.
    shown: Drawing,
}

struct Left {
    since: Instant,
    /// Tells when the user works on. Stops listening when nobody has it any
    /// more.
    watching: Option<Arc<dyn Watching>>,
}

fn lock(app: &AppHandle) -> MutexGuard<'_, Inner> {
    app.state::<Marks>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// A task begins. What the one before it has left goes away, and the overlays
/// open while the agent takes its first look.
pub fn begin(app: &AppHandle, mode: ModeName) {
    let turn = take_down(app);
    {
        let mut inner = lock(app);
        inner.mode = mode;
        inner.drawings.language = voice::language(app);
    }
    tauri::async_runtime::spawn(open(app.clone(), turn));
}

/// Opens the overlays, or opens them anew for other displays.
async fn open(app: AppHandle, turn: u64) {
    let opened = async {
        let displays = overlay::displays(&app)?;
        let windows = overlay::open(&app, overlay::Kind::Agent)
            .await?
            .unwrap_or_default();
        let canvases = windows
            .into_iter()
            .map(|window| {
                Ok(Canvas {
                    page: page(&window)?,
                    window,
                    shown: Drawing::default(),
                })
            })
            .collect::<tauri::Result<Vec<_>>>()?;
        Ok::<_, tauri::Error>((displays, canvases))
    };
    let (displays, canvases) = match opened.await {
        Ok(opened) => opened,
        Err(error) => {
            // The card still shows every step.
            tracing::error!(%error, "could not open the overlay");
            return;
        }
    };
    let (unused, button) = {
        let mut inner = lock(&app);
        if inner.turn == turn {
            inner.displays = displays;
            // It was made for the displays as they were before.
            let button = inner.button.take();
            (mem::replace(&mut inner.canvases, canvases), button)
        } else {
            // The task was over before they were open.
            (canvases, None)
        }
    };
    close(unused);
    overlay::close(button.into_iter().map(|(button, _)| button).collect());
    draw(&app);
    lift(&app).await;
    // The answer may have come sooner, and then there was no display for it.
    settle_button(&app).await;
}

fn close(canvases: Vec<Canvas>) {
    overlay::close(canvases.into_iter().map(|canvas| canvas.window).collect());
}

fn page(window: &WebviewWindow) -> tauri::Result<Page> {
    let (corner, size) = (window.inner_position()?, window.inner_size()?);
    Ok(Page::new(
        (corner.x, corner.y),
        (size.width, size.height),
        System::page_scale(window.scale_factor()?),
        // Windows counts in pixels.
        cfg!(target_os = "macos"),
    ))
}

/// Draws a step or an explanation. `moves_agent` says that the agent may get out
/// of the way for it. Call [`add`] first.
pub async fn show(app: &AppHandle, moves_agent: bool) {
    let (pointer, on_top) = System::run(app, |platform| {
        let pointer = platform.input.pointer().ok();
        Ok((pointer, on_top(platform.apps.as_ref())))
    })
    .await
    .unwrap_or_default();
    let (controls, seen, in_background) = {
        let mut inner = lock(app);
        inner.pointer = pointer;
        inner.on_top = on_top;
        (
            inner.is_followed.then(|| inner.drawings.controls()),
            inner.drawings.areas(),
            inner.mode == ModeName::Background,
        )
    };
    if let Some(controls) = controls {
        remember(app, controls).await;
    }
    // The window may be behind others, and then nothing is drawn on those.
    if in_background {
        keep_up(app, false, false).await;
    }
    if moves_agent && !seen.is_empty() {
        orb::make_way(app, &seen).await;
    }
    move_button(app);
    draw(app);
    // Nobody waits for this: it only matters if a menu has just been opened, or
    // if the card is put away.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        lift(&app).await;
        settle_button(&app).await;
    });
}

/// The window in front, if it lies over everything that is drawn.
fn on_top(apps: &dyn Apps) -> Option<(WindowId, Option<Rect>)> {
    if !apps.front_hides_drawings().unwrap_or(false) {
        return None;
    }
    let front = apps.front().ok().flatten()?;
    Some((front.id, apps.front_area().ok().flatten()))
}

/// Remembers where the controls of a window are. Something may have to be
/// written beside them.
pub fn looked_at(app: &AppHandle, window: &WindowContents) {
    let around = |one: Rect, other: Rect| {
        let (x, y) = (one.x.min(other.x), one.y.min(other.y));
        let right = (one.x + one.width).max(other.x + other.width);
        let bottom = (one.y + one.height).max(other.y + other.height);
        Rect::new(x, y, right - x, bottom - y)
    };
    // What is around everything says it as well.
    let is_in_it = |element: &&Element| !["window", "group"].contains(&element.role);
    let controls = window.elements.iter().filter(is_in_it);
    let areas = controls.map(|element| element.bounds);
    let area = areas.filter(Rect::has_size).reduce(around);
    lock(app).looked_at = area.map(|area| (window.window, area));
}

/// Takes in what is to be drawn next. A step that is shown again stays where it
/// is: then this returns true.
pub fn add(app: &AppHandle, report: &StepReport) -> bool {
    let mut inner = lock(app);
    let mode = inner.mode;
    inner.covered.clear();
    inner.ticks = 0;
    // What Sky-Dev does itself is over before anything could move.
    inner.is_followed = mode == ModeName::Guide || report.deed.is_none();
    inner.drawings.add(report, mode)
}

async fn pointer(app: &AppHandle) -> Option<Point> {
    System::run(app, |platform| platform.input.pointer())
        .await
        .ok()
}

/// Keeps the numbers of the marked controls right, also when another window of
/// the same app is read in between.
async fn remember(app: &AppHandle, controls: Vec<u32>) {
    let kept = System::run(app, move |platform| platform.accessibility.keep(&controls)).await;
    if let Err(error) = kept {
        tracing::debug!(%error, "could not keep the marked controls");
    }
}

/// A menu that was opened a moment ago lies over the drawings otherwise.
async fn lift(app: &AppHandle) {
    if let Err(error) = System::run(app, |platform| platform.apps.lift_drawings()).await {
        tracing::warn!(%error, "the drawings may be behind other windows");
    }
}

/// Sends every display what it shows now, if that is something else than
/// before.
fn draw(app: &AppHandle) {
    // Asked before anything is locked: the answer comes from the thread that
    // draws the windows, which may be waiting for us.
    let agent = orb::area(app);
    let status = view::read(app, view::View::status);
    let status = status.map(|(mode, paused)| Status { mode, paused });
    let can_be_cleared = {
        let mut inner = lock(app);
        let on_top = inner.on_top();
        let Inner {
            mode,
            drawings,
            canvases,
            pointer,
            button,
            ..
        } = &mut *inner;
        // Words about no place in particular are said where the agent is, or
        // else where the user is.
        let beside = on_top.flatten();
        let their_place = beside.or(agent).map(|area| area.center()).or(*pointer);
        let says_captions = canvases
            .iter()
            .position(|canvas| their_place.is_some_and(|place| canvas.page.shows(place)))
            .unwrap_or(0);
        let besides = Besides {
            agent,
            button: button.as_ref().map(|(_, area)| *area),
            on_top,
            status,
        };
        for (index, canvas) in canvases.iter_mut().enumerate() {
            let drawing = drawings.on(&canvas.page, &besides, index == says_captions);
            if drawing == canvas.shown {
                continue;
            }
            let label = canvas.window.label();
            if let Err(error) = canvas.window.emit_to(label, EVENT, drawing.clone()) {
                tracing::error!(%error, "could not draw on the overlay");
            }
            canvas.shown = drawing;
        }
        drawings.can_be_cleared(*mode)
    };
    view::set_marks(app, can_be_cleared);
}

/// What has become of everything that is marked. The marks move along, and if
/// `moves_agent`, the agent does not stay on what the user has to see. `is_away`
/// says that they are in another app than the step.
pub async fn keep_up(app: &AppHandle, moves_agent: bool, is_away: bool) -> Glance {
    let (known, covered, closely, turn, displays) = {
        let mut inner = lock(app);
        inner.ticks += 1;
        let ticks = inner.ticks;
        (
            inner.drawings.known(),
            inner.covered.clone(),
            ticks % TICKS_TO_LOOK_CLOSELY == 1,
            inner.turn,
            (ticks.is_multiple_of(TICKS_TO_COUNT_DISPLAYS) && !inner.canvases.is_empty())
                .then(|| inner.displays.clone()),
        )
    };
    // There is none while they are asleep.
    if let Some(before) = displays
        && overlay::displays(app).is_ok_and(|now| !now.is_empty() && now != before)
    {
        tracing::info!("the displays have changed");
        tauri::async_runtime::spawn(open(app.clone(), turn));
    }

    let before = known.clone();
    let seen = System::run(app, move |platform| {
        let mut covered = covered;
        let mut controls = Vec::new();
        for known in known {
            let now = match platform.accessibility.check(known.id) {
                Ok(now) => now,
                Err(PlatformError::ControlGone) => continue,
                // The app is busy, and has moved nothing.
                Err(_) => known,
            };
            if closely {
                covered.retain(|id| *id != now.id);
                if platform.accessibility.place_in_sight(now.id) == Ok(None) {
                    covered.push(now.id);
                }
            }
            controls.push(now);
        }
        let last_input = platform
            .input
            .idle_for()
            .and_then(|idle| Instant::now().checked_sub(idle));
        let on_top = on_top(platform.apps.as_ref());
        Ok((
            controls,
            covered,
            platform.apps.front()?,
            on_top,
            last_input,
        ))
    })
    .await;
    let (mut controls, covered, front, on_top, last_input) = match seen {
        Ok(seen) => seen,
        Err(error) => {
            tracing::debug!(%error, "could not follow what is marked");
            return Glance {
                controls: before,
                ..Glance::default()
            };
        }
    };
    // For the step it is the same whether a control was scrolled away or lies
    // under something: the user cannot click it.
    for control in &mut controls {
        if covered.contains(&control.id) {
            let Rect { x, y, .. } = control.bounds;
            control.bounds = Rect::new(x, y, 0.0, 0.0);
        }
    }
    let seen = {
        let mut inner = lock(app);
        if inner.turn == turn {
            inner.covered = covered;
            inner.on_top = on_top;
            inner.drawings.follow(&controls, is_away);
        }
        inner.drawings.areas()
    };
    // It may have grown since, or the pointer has left it, or the control has
    // come under it.
    if closely && moves_agent {
        if !seen.is_empty() {
            orb::make_way(app, &seen).await;
        }
        // The words may be about no place at all, and the agent still comes and goes.
        move_button(app);
    }
    draw(app);
    Glance {
        controls,
        front,
        last_input,
    }
}

/// The step is over. Nothing of it stays.
pub fn wipe(app: &AppHandle) {
    lock(app).drawings.clear();
    draw(app);
}

/// Draws the step anew, so that it catches the eye again.
pub fn again(app: &AppHandle) {
    lock(app).drawings.again();
    draw(app);
    settle_button_soon(app);
}

/// The user wants a clean screen. A step goes on, and the next one is drawn
/// again.
pub fn clear(app: &AppHandle) {
    let is_over = {
        let mut inner = lock(app);
        inner.drawings.wipe();
        inner.left.is_some()
    };
    if is_over {
        take_down(app);
    }
    draw(app);
    // There is nothing left that it could clear.
    settle_button_soon(app);
}

/// A task was paused, or goes on. The place at the bottom says so.
pub fn draw_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { draw(&app) });
}

fn settle_button_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { settle_button(&app).await });
}

/// The task is over. What was explained stays until the user works on. The answer is on
/// the card. Whoever stopped the task gets none, and wants a clean screen.
pub async fn end(app: &AppHandle, watching: Option<Arc<dyn Watching>>, has_answer: bool) {
    let pointer = pointer(app).await;
    let turn = {
        let mut inner = lock(app);
        inner.pointer = pointer;
        inner.drawings.end_step();
        if !has_answer {
            inner.drawings.clear();
        }
        if inner.drawings.is_empty() {
            None
        } else {
            inner.left = Some(Left {
                since: Instant::now(),
                watching,
            });
            Some(inner.turn)
        }
    };
    let Some(turn) = turn else {
        take_down(app);
        draw(app);
        return;
    };
    draw(app);
    tauri::async_runtime::spawn(stay(app.clone(), turn));
}

/// Looks after what is left, without taking a picture of anything.
async fn stay(app: AppHandle, turn: u64) {
    settle_button(&app).await;
    loop {
        sleep(FOLLOW).await;
        let is_over = {
            let inner = lock(&app);
            if inner.turn != turn {
                return;
            }
            inner.drawings.is_empty()
                || inner
                    .left
                    .as_ref()
                    .is_none_or(|left| left.since.elapsed() >= MOST_TIME_LEFT)
        };
        if is_over {
            take_down(&app);
            draw(&app);
            return;
        }
        keep_up(&app, true, false).await;
    }
}

/// The user turned the wheel. The system waits for this, so it has to be quick.
pub fn scrolled(app: &AppHandle, event: UserEvent) {
    if event.in_our_window || !lock(app).drawings.scrolled() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move { draw(&app) });
}

/// The user did something after the task. This has to be quick as well.
pub fn touched(app: &AppHandle, event: UserEvent) {
    let at = match event.input {
        // Whoever scrolls is still reading.
        UserInput::Wheel => return scrolled(app, event),
        UserInput::KeyDown { .. } if !event.in_our_window => None,
        // Not every system knows at once whose window a click went to.
        UserInput::ButtonDown { at, .. } => Some(at),
        _ => return,
    };
    let turn = {
        let inner = lock(app);
        // They were working on something else all the time. That does not say
        // that they have read it.
        if inner.mode == ModeName::Background {
            return;
        }
        inner.turn
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let ours = match at {
            Some(at) => System::run(&app, move |platform| platform.apps.ours_at(at)).await,
            None => Ok(Some(false)),
        };
        // By now the next task may have begun.
        if ours != Ok(Some(true)) && lock(&app).turn == turn {
            let could_be_cleared = can_be_cleared(&app);
            take_down(&app);
            if at.is_none() && could_be_cleared {
                lock(&app).taken_by_key = Some(Instant::now());
            }
            draw(&app);
        }
    });
}

/// Closes everything, and returns the number of whatever comes next.
fn take_down(app: &AppHandle) -> u64 {
    let (old, turn) = {
        let mut inner = lock(app);
        let turn = inner.turn + 1;
        let empty = Inner {
            turn,
            mode: inner.mode,
            ..Inner::default()
        };
        (mem::replace(&mut *inner, empty), turn)
    };
    close(old.canvases);
    overlay::close(old.button.into_iter().map(|(button, _)| button).collect());
    // Ends the watching, which can wait for the thread that watches.
    drop(old.left.and_then(|left| left.watching));
    turn
}

/// Shows the button that clears the screen where there is no other: after a
/// task, and in a guide while the card is put away. Takes it away when there is
/// nothing to clear.
pub async fn settle_button(app: &AppHandle) {
    let card_is_there = panel::is_there(app);
    let (over, unwanted, turn) = {
        let mut inner = lock(app);
        if !inner.wants_button(card_is_there) {
            (None, inner.button.take(), inner.turn)
        } else if inner.button.is_some() {
            return;
        } else {
            let over = inner.canvas().map(|canvas| canvas.window.clone());
            (over, None, inner.turn)
        }
    };
    overlay::close(unwanted.into_iter().map(|(button, _)| button).collect());
    let Some(over) = over else {
        return;
    };
    match button(app, &over) {
        Ok(button) => {
            // The card may have come back while it was built.
            let card_is_there = panel::is_there(app);
            let unused = {
                let mut inner = lock(app);
                let is_wanted = inner.wants_button(card_is_there) && inner.button.is_none();
                if inner.turn == turn && is_wanted {
                    inner.button = Some(button);
                    None
                } else {
                    Some(button.0)
                }
            };
            overlay::close(unused.into_iter().collect());
            // What is written keeps off it.
            draw(app);
            lift(app).await;
        }
        // The card, the tray and the voice can do the same.
        Err(error) => tracing::error!(%error, "could not show the button that clears the screen"),
    }
}

fn button(app: &AppHandle, over: &WebviewWindow) -> tauri::Result<(WebviewWindow, Rect)> {
    let (width, height) = BUTTON;
    // The page says what it belongs to.
    let what = if lock(app).left.is_some() {
        "left"
    } else {
        "guide"
    };
    let label = format!(
        "{BUTTON_LABEL}{what}-{}",
        BUTTONS.fetch_add(1, Ordering::Relaxed)
    );
    let button = overlay::drawn_on(app, label, MARKS_TITLE)?
        .inner_size(width, height)
        // Windows makes small windows wider than they should be otherwise, and
        // the rest of them would take clicks as well.
        .min_inner_size(width, height)
        // A Mac uses up the first click on a window that is not in front.
        .accept_first_mouse(true)
        .build()?;
    let marked = lock(app).drawings.areas();
    let placed = button_area(app, over, &marked)
        .and_then(|(area, there)| overlay::put(&button, area).map(|()| there));
    match placed {
        Ok(there) => Ok((button, there)),
        Err(error) => {
            // The user has worked on in the meantime, and the display that it
            // was for has no window of ours any more.
            overlay::close(vec![button]);
            Err(error)
        }
    }
}

/// Moves the button that clears the screen off what is marked now, and off the agent.
pub fn move_button(app: &AppHandle) {
    let (button, before, over, marked) = {
        let inner = lock(app);
        let Some((button, area)) = &inner.button else {
            return;
        };
        let Some(canvas) = inner.canvas() else {
            return;
        };
        (
            button.clone(),
            *area,
            canvas.window.clone(),
            inner.drawings.areas(),
        )
    };
    let moved = button_area(app, &over, &marked).and_then(|(area, there)| {
        if there != before {
            overlay::put(&button, area)?;
        }
        Ok(there)
    });
    match moved {
        Ok(there) => {
            if let Some((_, area)) = &mut lock(app).button {
                *area = there;
            }
        }
        Err(error) => tracing::warn!(%error, "could not move the button that clears the screen"),
    }
}

/// Where the button belongs on the display of an overlay: for the window
/// itself, and in screen units.
fn button_area(
    app: &AppHandle,
    over: &WebviewWindow,
    marked: &[Rect],
) -> tauri::Result<(Area, Rect)> {
    let monitor = over
        .current_monitor()?
        .or(over.primary_monitor()?)
        .ok_or(tauri::Error::WindowNotFound)?;
    let scale = monitor.scale_factor();
    // Pixels to a unit of the screen. Windows counts in pixels.
    let unit = if cfg!(target_os = "macos") {
        scale
    } else {
        1.0
    };
    let page = System::page_scale(scale) / unit;
    let room = monitor.work_area();
    let display = Rect::new(
        f64::from(room.position.x) / unit,
        f64::from(room.position.y) / unit,
        f64::from(room.size.width) / unit,
        f64::from(room.size.height) / unit,
    );
    let size = (BUTTON.0 * page, BUTTON.1 * page);
    // Nor does it stand on the agent, or where that is on its way to.
    let mut taken = orb::taken(app);
    taken.extend_from_slice(marked);
    let there = places::for_button(display, size, MARGIN * page, &taken);
    let pixels = |length: f64| (length * unit).round();
    let area = Area {
        corner: PhysicalPosition::new(pixels(there.x) as i32, pixels(there.y) as i32),
        size: PhysicalSize::new(pixels(there.width) as u32, pixels(there.height) as u32),
        scale,
    };
    Ok((area, there))
}

/// Whether a window is the small button that clears the screen.
pub fn is_button(window: &WebviewWindow) -> bool {
    window.label().starts_with(BUTTON_LABEL)
}

/// Everything on the screen that the user has to see. What they are to use, or to allow,
/// comes last.
pub fn areas(app: &AppHandle) -> Vec<Rect> {
    lock(app).drawings.areas()
}

/// Whether something that a task has explained is still there after its end.
pub fn are_left(app: &AppHandle) -> bool {
    lock(app).left.is_some()
}

/// Whether there is something on the screen that the user can clear.
pub fn can_be_cleared(app: &AppHandle) -> bool {
    let inner = lock(app);
    inner.drawings.can_be_cleared(inner.mode)
}

/// The same for the talk key. It is a key as well, and the first thing that it
/// does in another app is to take away what the user is about to talk of.
pub fn were_there(app: &AppHandle) -> bool {
    can_be_cleared(app)
        || lock(app)
            .taken_by_key
            .is_some_and(|taken| taken.elapsed() < TIME_FOR_ALL_KEYS)
}
