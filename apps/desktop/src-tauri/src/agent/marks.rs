//! Draws on the screen: where a step happens, and what is pointed out. What is
//! left of an answer goes away as soon as the user works on.

use std::{
    mem,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use sky_core::{Glance, StepReport};
use sky_platform::{MARKS_TITLE, PlatformError, Rect, UserEvent, UserInput, Watching};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};
use tokio::time::sleep;

use super::{
    drawing::{Drawing, Drawings, Page},
    view,
};
use crate::{
    overlay::{self, Displays},
    panel,
    platform::System,
    preferences::ModeName,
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

/// The button that takes everything off the screen, with room for its shadow.
const BUTTON: (f64, f64) = (168.0, 60.0);
/// Between the button and the bottom of the display.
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
    canvases: Vec<Canvas>,
    displays: Displays,
    ticks: u32,
    /// Set once the task is over.
    left: Option<Left>,
    button: Option<WebviewWindow>,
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
    /// Tells when the user works on. Stops listening when it is dropped.
    watching: Option<Box<dyn Watching>>,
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
    lock(app).mode = mode;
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
            // The bar still shows every step.
            tracing::error!(%error, "could not open the overlay");
            return;
        }
    };
    let unused = {
        let mut inner = lock(&app);
        if inner.turn == turn {
            inner.displays = displays;
            mem::replace(&mut inner.canvases, canvases)
        } else {
            // The task was over before they were open.
            canvases
        }
    };
    close(unused);
    draw(&app);
    lift(&app).await;
}

fn close(canvases: Vec<Canvas>) {
    overlay::close(canvases.into_iter().map(|canvas| canvas.window).collect());
}

fn page(window: &WebviewWindow) -> tauri::Result<Page> {
    let (corner, size) = (window.inner_position()?, window.inner_size()?);
    Ok(Page::new(
        (corner.x, corner.y),
        (size.width, size.height),
        window.scale_factor()?,
        // Windows counts in pixels.
        cfg!(target_os = "macos"),
    ))
}

/// Draws a step or an explanation. A step that is shown again stays where it
/// is. `moves_bar` says that the bar may get out of the way for it.
pub async fn show(app: &AppHandle, report: &StepReport, moves_bar: bool) {
    let (controls, focus) = {
        let mut inner = lock(app);
        let mode = inner.mode;
        inner.drawings.add(report, mode);
        inner.covered.clear();
        inner.ticks = 0;
        // What Sky-Dev does itself is over before anything could move.
        let is_followed = mode == ModeName::Guide || report.deed.is_none();
        (
            is_followed.then(|| inner.drawings.controls()),
            inner.drawings.focus(),
        )
    };
    if let Some(controls) = controls {
        remember(app, controls).await;
    }
    if moves_bar && let Some(focus) = focus {
        panel::make_way(app, focus).await;
    }
    draw(app);
    // Nobody waits for this: it only matters if a menu has just been opened.
    let app = app.clone();
    tauri::async_runtime::spawn(async move { lift(&app).await });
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
    let bar = panel::place(app);
    let can_be_cleared = {
        let mut inner = lock(app);
        let Inner {
            mode,
            drawings,
            canvases,
            ..
        } = &mut *inner;
        // Words about no place in particular are said where the bar is.
        let says_captions = canvases
            .iter()
            .position(|canvas| bar.is_some_and(|bar| canvas.page.shows(bar.center())))
            .unwrap_or(0);
        for (index, canvas) in canvases.iter_mut().enumerate() {
            let drawing = drawings.on(&canvas.page, bar, index == says_captions);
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

/// What has become of everything that is marked. The marks move along.
pub async fn keep_up(app: &AppHandle) -> Glance {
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
    if let Some(before) = displays
        && overlay::displays(app).is_ok_and(|now| now != before)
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
                if !platform.accessibility.in_sight(now.id).unwrap_or(true) {
                    covered.push(now.id);
                }
            }
            controls.push(now);
        }
        Ok((controls, covered, platform.apps.front()?))
    })
    .await;
    let (mut controls, covered, front) = match seen {
        Ok(seen) => seen,
        Err(error) => {
            tracing::debug!(%error, "could not follow what is marked");
            return Glance {
                controls: before,
                front: None,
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
    {
        let mut inner = lock(app);
        if inner.turn == turn {
            inner.covered = covered;
            inner.drawings.follow(&controls);
        }
    }
    draw(app);
    Glance { controls, front }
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
}

/// The task is over. What was explained stays until the user works on, and so
/// does the answer if nobody can read it in the bar. Whoever stopped the task
/// gets none, and wants a clean screen.
pub async fn end(app: &AppHandle, mut watching: Option<Box<dyn Watching>>, answer: Option<&str>) {
    let bar_is_there = panel::place(app).is_some();
    let turn = {
        let mut inner = lock(app);
        inner.drawings.end_step();
        match answer {
            Some(answer) if !bar_is_there => inner.drawings.say(answer),
            Some(_) => {}
            None => inner.drawings.clear(),
        }
        if inner.drawings.is_empty() {
            None
        } else {
            inner.left = Some(Left {
                since: Instant::now(),
                watching: watching.take(),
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
    settle_button(app).await;
    tauri::async_runtime::spawn(stay(app.clone(), turn));
}

/// Looks after what is left, without taking a picture of anything.
async fn stay(app: AppHandle, turn: u64) {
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
        keep_up(&app).await;
    }
}

/// The user did something after the task. The system waits for this, so it has
/// to be quick.
pub fn touched(app: &AppHandle, event: UserEvent) {
    // The wheel is not on the list: whoever scrolls is still reading.
    let at = match event.input {
        UserInput::KeyDown { .. } if !event.in_our_window => None,
        // Not every system knows at once whose window a click went to.
        UserInput::ButtonDown { at, .. } => Some(at),
        _ => return,
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let ours = match at {
            Some(at) => System::run(&app, move |platform| platform.apps.ours_at(at)).await,
            None => Ok(Some(false)),
        };
        if ours != Ok(Some(true)) {
            take_down(&app);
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
    overlay::close(old.button.into_iter().collect());
    // Ends the watching, which can wait for the thread that watches.
    drop(old.left.and_then(|left| left.watching));
    turn
}

/// Shows the button that clears the screen where there is no other: after a
/// task, and in a guide while the bar is put away.
pub async fn settle_button(app: &AppHandle) {
    let bar_is_there = panel::place(app).is_some();
    let (wanted, over, unwanted) = {
        let mut inner = lock(app);
        let guides = inner.mode == ModeName::Guide && !inner.canvases.is_empty();
        let wanted = inner.left.is_some() || (guides && !bar_is_there);
        if !wanted {
            (false, None, inner.button.take())
        } else if inner.button.is_some() {
            return;
        } else {
            // On the display that has something on it.
            let canvas = inner
                .canvases
                .iter()
                .find(|canvas| canvas.shown != Drawing::default())
                .or(inner.canvases.first());
            (true, canvas.map(|canvas| canvas.window.clone()), None)
        }
    };
    overlay::close(unwanted.into_iter().collect());
    let Some(over) = over.filter(|_| wanted) else {
        return;
    };
    let turn = lock(app).turn;
    match button(app, &over) {
        Ok(button) => {
            let unused = {
                let mut inner = lock(app);
                if inner.turn == turn && inner.button.is_none() {
                    inner.button = Some(button);
                    None
                } else {
                    Some(button)
                }
            };
            overlay::close(unused.into_iter().collect());
            lift(app).await;
        }
        // The bar, the tray and the voice can do the same.
        Err(error) => tracing::error!(%error, "could not show the button that clears the screen"),
    }
}

/// The button stands at the bottom, in the middle, where it is in the way of
/// the least. If the bar is there, it stands at the top.
fn button(app: &AppHandle, over: &WebviewWindow) -> tauri::Result<WebviewWindow> {
    let (width, height) = BUTTON;
    let label = format!("{BUTTON_LABEL}{}", BUTTONS.fetch_add(1, Ordering::Relaxed));
    let button = overlay::drawn_on(app, label, MARKS_TITLE)?
        .inner_size(width, height)
        // Windows makes small windows wider than they should be otherwise, and
        // the rest of them would take clicks as well.
        .min_inner_size(width, height)
        // A Mac uses up the first click on a window that is not in front.
        .accept_first_mouse(true)
        .build()?;
    if let Some(monitor) = over.current_monitor()? {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let across = (f64::from(area.size.width) - width * scale) / 2.0;
        let down = if panel::is_low(app) {
            MARGIN * scale
        } else {
            f64::from(area.size.height) - (height + MARGIN) * scale
        };
        button.set_position(PhysicalPosition::new(
            area.position.x + across.round() as i32,
            area.position.y + down.round() as i32,
        ))?;
        // Another scaling makes it another size.
        button.set_size(tauri::LogicalSize::new(width, height))?;
    }
    Ok(button)
}

/// Whether there is something on the screen that the user can clear.
pub fn can_be_cleared(app: &AppHandle) -> bool {
    let inner = lock(app);
    inner.drawings.can_be_cleared(inner.mode)
}
