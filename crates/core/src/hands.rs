//! Carries out steps on a real computer.
//!
//! Every step is cut into pieces that take a few milliseconds. Between any two
//! of them the task can be stopped, and the user can take over.

use std::{
    ops::RangeInclusive,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use sky_platform::{
    Element, Gesture, Key, MouseButton, OpenWindow, Platform, PlatformError, Point, Result,
    WindowContents, WindowId, app_in_words,
};
use tokio::time::{Instant, sleep};

use crate::{
    Hands, Move, Pace, Session,
    follow::{has_words, is_app},
};

/// Between moving the pointer and pressing, so that the app notices it first.
const HOVER: Duration = Duration::from_millis(40);
const DRAG_STEPS: u32 = 12;
const DRAG_PACE: Duration = Duration::from_millis(15);
/// Address bars and search fields complete what is typed. An Enter that comes too
/// early opens what they have guessed before. An app that is slow to take the text
/// gets more time.
const TIME_TO_COMPLETE: RangeInclusive<Duration> =
    Duration::from_millis(150)..=Duration::from_millis(1500);
/// Characters typed in one piece.
const PIECE: usize = 20;
const APP_START: Duration = Duration::from_secs(10);
/// In the background, a new window that has another name than the app may be one
/// that the user has just opened. The right one gets so long to come up.
const STRANGER: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(200);
/// How long something may lie over a control that is about to go, such as the
/// window that was in front a moment ago.
const TIME_TO_CLEAR: Duration = Duration::from_millis(700);
/// Window titles that a model gets to see when it asks for one that is not there.
const MOST_TITLES: usize = 15;

/// The way to the computer for one task. Closes when the task is stopped.
pub struct Access {
    platform: Arc<Platform>,
    session: Arc<Session>,
    /// Held while a piece runs, so that letting go never happens in between.
    acting: Mutex<()>,
}

impl Access {
    #[must_use]
    pub fn new(platform: Arc<Platform>, session: Arc<Session>) -> Self {
        Self {
            platform,
            session,
            acting: Mutex::new(()),
        }
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.acting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs one piece on a thread that may block. Does nothing if the task was
    /// stopped or the user has taken over.
    async fn run<T: Send + 'static>(
        self: &Arc<Self>,
        piece: impl FnOnce(&Platform) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let access = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let _turn = access.turn();
            if access.session.is_stopped() || access.session.is_paused() {
                return Err(PlatformError::Interrupted);
            }
            piece(&access.platform)
        })
        .await
        .map_err(|error| PlatformError::system("Using the computer", error))?
    }

    /// Releases every key and button, after the piece that is running. Call
    /// when a task has ended. Blocks for a few milliseconds.
    pub fn let_go(&self) -> Result<()> {
        let _turn = self.turn();
        self.platform.input.release_all()
    }

    /// Opens an app or finds its window. `None` if it opened without one.
    async fn open(self: &Arc<Self>, name: &str, quietly: bool) -> Result<Option<WindowId>> {
        let (before, front) = self
            .run(|platform| Ok((platform.apps.windows()?, platform.apps.front()?)))
            .await?;
        let wanted = words(name);
        let is_named = |window: &&OpenWindow| {
            let known = app_in_words(&window.app, &window.title);
            [window.app.as_str(), known]
                .iter()
                .any(|name| words(name) == wanted)
        };
        if let Some(open) = before.iter().find(is_named) {
            return Ok(Some(open.id));
        }
        // By whole words: "Change your password" is not Word.
        let is_it = |window: &&OpenWindow| is_app(window, name);
        let app = name.to_owned();
        self.run(move |platform| platform.apps.open(&app, quietly))
            .await?;
        let start = Instant::now();
        while start.elapsed() < APP_START {
            sleep(LOOK_AGAIN).await;
            let (now, front_now) = self
                .run(|platform| Ok((platform.apps.windows()?, platform.apps.front()?)))
                .await?;
            let new: Vec<_> = now
                .iter()
                .filter(|window| !before.iter().any(|known| known.id == window.id))
                .collect();
            let others = !quietly || start.elapsed() >= STRANGER;
            let found = new.iter().copied().find(is_it);
            if let Some(window) = found.or_else(|| new.first().copied().filter(|_| others)) {
                return Ok(Some(window.id));
            }
            // Many apps have one window only. If that is open already, the system
            // brings it to the front, or does nothing if that is not wanted. An
            // app that starts is there a moment before its window is.
            let came = front_now.filter(|now| {
                !quietly
                    && front.as_ref().is_none_or(|before| before.id != now.id)
                    && before.iter().any(|open| open.id == now.id)
            });
            if came.is_some() {
                return Ok(came.map(|window| window.id));
            }
            if quietly
                && others
                && let Some(window) = now.iter().find(is_it)
            {
                return Ok(Some(window.id));
            }
        }
        Ok(None)
    }

    async fn find_window(self: &Arc<Self>, title: &str) -> Result<OpenWindow> {
        let mut windows = self.run(|platform| platform.apps.windows()).await?;
        let wanted = words(title);
        let found = [
            |window: &OpenWindow, wanted: &str| words(&window.title) == wanted,
            |window: &OpenWindow, wanted: &str| {
                words(app_in_words(&window.app, &window.title)) == wanted
            },
            // By whole words, as above. Only a longer title may be cut off.
            |window: &OpenWindow, wanted: &str| has_words(&window.title, wanted),
            is_app,
            |window: &OpenWindow, wanted: &str| {
                wanted.contains(' ') && words(&window.title).contains(wanted)
            },
        ]
        .iter()
        .find_map(|fits| windows.iter().position(|window| fits(window, &wanted)));
        match found {
            Some(index) if !wanted.is_empty() => Ok(windows.swap_remove(index)),
            _ => Err(PlatformError::NoSuchWindow {
                title: title.to_owned(),
                open: windows
                    .iter()
                    .take(MOST_TITLES)
                    .map(|window| format!("“{}”", window.title))
                    .collect::<Vec<_>>()
                    .join(", "),
            }),
        }
    }

    /// Makes sure that a control is still what the safety gate judged, and
    /// returns it as it is now.
    async fn check(self: &Arc<Self>, element: &Element) -> Result<Element> {
        let id = element.id;
        let now = self
            .run(move |platform| platform.accessibility.check(id))
            .await?;
        if now.label != element.label || now.secure != element.secure || !now.enabled {
            return Err(PlatformError::ControlChanged);
        }
        Ok(now)
    }

    async fn perform(self: &Arc<Self>, element: &Element, gesture: Gesture) -> Result<()> {
        self.check(element).await?;
        let id = element.id;
        self.run(move |platform| platform.accessibility.perform(id, &gesture))
            .await
    }
}

/// Lower case, with single spaces instead of punctuation.
fn words(text: &str) -> String {
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Uses the real mouse and keyboard.
pub struct ControlHands {
    access: Arc<Access>,
    /// How long the app gets to show what a step did.
    settle: Duration,
}

impl ControlHands {
    #[must_use]
    pub fn new(access: Arc<Access>) -> Self {
        Self {
            access,
            settle: Pace::Normal.settle(),
        }
    }

    /// Waits after each step as long as the user wants it to.
    #[must_use]
    pub const fn at(mut self, pace: Pace) -> Self {
        self.settle = pace.settle();
        self
    }

    /// Returns as soon as a step is done. For a step that nothing looks at
    /// afterwards.
    #[must_use]
    pub fn at_once(mut self) -> Self {
        self.settle = Duration::ZERO;
        self
    }

    async fn move_to(&self, to: Point) -> Result<()> {
        let moved = self
            .access
            .run(move |platform| {
                let moves = platform.input.pointer()? != to;
                if moves {
                    platform.input.move_to(to)?;
                }
                Ok(moves)
            })
            .await?;
        // What the pointer is on already has noticed it.
        if moved {
            sleep(HOVER).await;
        }
        Ok(())
    }

    /// Where to point, now that the control may have moved a little.
    async fn aim(&self, at: Point, element: Option<&Element>) -> Result<Point> {
        let Some(element) = element else {
            return Ok(at);
        };
        let now = self.access.check(element).await?.bounds;
        // Scrolled out of view: something else is in its place.
        if !now.has_size() {
            return Err(PlatformError::ControlGone);
        }
        let before = element.bounds;
        // The model has seen this very place, and chosen it.
        if at != before.center() {
            let moved = Point::new(at.x + now.x - before.x, at.y + now.y - before.y);
            return Ok([moved, at]
                .into_iter()
                .find(|place| now.contains(*place))
                .unwrap_or_else(|| now.center()));
        }
        // The safety gate has judged this control. If something lies over it, a
        // click would reach that instead.
        let (id, middle) = (element.id, now.center());
        let start = Instant::now();
        loop {
            let seen = self
                .access
                .run(move |platform| platform.accessibility.place_in_sight(id))
                .await;
            match seen {
                Ok(Some(place)) => return Ok(place),
                Ok(None) => {}
                // Not every app can tell.
                Err(_) => return Ok(middle),
            }
            if self.is_only_its_name(element, middle).await {
                return Ok(middle);
            }
            if start.elapsed() >= TIME_TO_CLEAR {
                return Err(PlatformError::Covered);
            }
            sleep(LOOK_AGAIN).await;
        }
    }

    /// Whether nothing lies there but the control's own name, or something
    /// without one. Pages often draw a box of their own over the real one, and
    /// a click on what is written beside it ticks both.
    async fn is_only_its_name(&self, control: &Element, at: Point) -> bool {
        let there = self
            .access
            .run(move |platform| {
                let there = platform.accessibility.read_at(at)?;
                let front = platform.apps.front()?;
                Ok(front
                    .is_some_and(|front| front.app == there.app)
                    .then_some(there))
            })
            .await;
        let Ok(Some(there)) = there else {
            return false;
        };
        there.elements.first().is_none_or(|there| {
            there.label == control.label
                || there.role == "text" && control.label.contains(&there.label)
        })
    }

    async fn click(&self, at: Point, button: MouseButton, count: u8) -> Result<()> {
        self.move_to(at).await?;
        self.access
            .run(move |platform| {
                refuse_our_place(platform, at)?;
                platform.input.click(button, count)
            })
            .await
    }

    async fn drag(&self, from: Point, to: Point) -> Result<()> {
        self.move_to(from).await?;
        self.access
            .run(move |platform| {
                refuse_our_place(platform, from)?;
                platform.input.press_button(MouseButton::Left)
            })
            .await?;
        for step in 1..=DRAG_STEPS {
            sleep(DRAG_PACE).await;
            let done = f64::from(step) / f64::from(DRAG_STEPS);
            let at = Point::new(
                from.x + (to.x - from.x) * done,
                from.y + (to.y - from.y) * done,
            );
            if let Err(error) = self
                .access
                .run(move |platform| platform.input.move_to(at))
                .await
            {
                // Dropping it halfway is better than holding on to it.
                self.access.let_go()?;
                return Err(error);
            }
        }
        sleep(HOVER).await;
        self.access
            .run(|platform| platform.input.release_button(MouseButton::Left))
            .await
    }

    async fn type_text(&self, text: &str) -> Result<()> {
        let (text, enter) = match text.strip_suffix('\n') {
            Some(before) if !before.is_empty() => (before, Some("\n")),
            _ => (text, None),
        };
        let mut slowest = Duration::ZERO;
        for piece in pieces(text) {
            let start = Instant::now();
            self.type_piece(piece).await?;
            slowest = slowest.max(start.elapsed());
        }
        if let Some(enter) = enter {
            let (least, most) = (*TIME_TO_COMPLETE.start(), *TIME_TO_COMPLETE.end());
            sleep((slowest * 3).clamp(least, most)).await;
            self.type_piece(enter).await?;
        }
        Ok(())
    }

    async fn type_piece(&self, piece: &str) -> Result<()> {
        let piece = piece.to_owned();
        self.access
            .run(move |platform| {
                // Every time, because typing can move to another field, and the
                // user may click into the card to say something.
                refuse_our_window(platform)?;
                refuse_secrets(platform)?;
                platform.input.type_text(&piece)
            })
            .await
    }

    async fn press_keys(&self, keys: &[Key]) -> Result<()> {
        let keys = keys.to_vec();
        self.access
            .run(move |platform| {
                refuse_our_window(platform)?;
                // These leave a password field alone.
                if !keys.iter().any(|key| [Key::Tab, Key::Escape].contains(key)) {
                    refuse_secrets(platform)?;
                }
                platform.input.press_keys(&keys)
            })
            .await
    }

    async fn show(&self, window: WindowId) -> Result<()> {
        self.access
            .run(move |platform| platform.apps.bring_to_front(window))
            .await
    }
}

/// Gives the keyboard back to the window behind Sky-Dev's own, if one of ours
/// has it. The user may just have used the panel, and what follows is meant
/// for the window behind it. Blocks for a moment.
pub fn leave_our_window(platform: &Platform) -> Result<()> {
    platform.apps.leave_ours()
}

/// Nothing that Sky-Dev does with the mouse is meant for itself. What it points at may
/// have moved under the agent or its card in the meantime.
fn refuse_our_place(platform: &Platform, at: Point) -> Result<()> {
    if platform.apps.ours_at(at)? == Some(true) {
        return Err(PlatformError::OwnWindow);
    }
    Ok(())
}

/// Nothing that Sky-Dev writes belongs into its own card. The user has gone there
/// to say something.
fn refuse_our_window(platform: &Platform) -> Result<()> {
    if platform.apps.ours_in_front()? {
        return Err(PlatformError::Interrupted);
    }
    Ok(())
}

/// The gate has already looked at the field the model meant. This looks at the
/// one that has the keyboard at this very moment.
fn refuse_secrets(platform: &Platform) -> Result<()> {
    match platform.accessibility.typing_is_secret() {
        Ok(true) => Err(PlatformError::PasswordField),
        Ok(false) => Ok(()),
        Err(error) => {
            // Some apps do not say. The gate asks the user about those.
            tracing::debug!(%error, "could not tell what has the keyboard");
            Ok(())
        }
    }
}

/// Cuts text into short pieces, and always after a line break: Enter may move
/// to another field.
fn pieces(text: &str) -> impl Iterator<Item = &str> {
    text.split_inclusive('\n').flat_map(|line| {
        let mut rest = line;
        std::iter::from_fn(move || {
            let end = rest
                .char_indices()
                .nth(PIECE)
                .map_or(rest.len(), |(index, _)| index);
            let (piece, others) = rest.split_at(end);
            rest = others;
            (!piece.is_empty()).then_some(piece)
        })
    })
}

#[async_trait::async_trait]
impl Hands for ControlHands {
    async fn act(&self, step: &Move) -> Result<()> {
        if !matches!(step, Move::OpenApp(_) | Move::FocusWindow(_)) {
            self.access.run(leave_our_window).await?;
        }
        match step {
            Move::Click {
                at,
                element,
                button,
                count,
            } => {
                let at = self.aim(*at, element.as_ref()).await?;
                self.click(at, *button, *count).await?;
            }
            Move::Drag { from, to } => self.drag(*from, *to).await?,
            Move::Scroll {
                at,
                element,
                right,
                down,
            } => {
                if let Some(at) = at {
                    let at = self.aim(*at, element.as_ref()).await?;
                    self.move_to(at).await?;
                }
                let (right, down) = (*right, *down);
                self.access
                    .run(move |platform| {
                        refuse_our_place(platform, platform.input.pointer()?)?;
                        platform.input.scroll(right, down)
                    })
                    .await?;
            }
            Move::TypeText(text) => self.type_text(text).await?,
            Move::PressKeys(keys) => self.press_keys(keys).await?,
            Move::OpenApp(name) => {
                if let Some(window) = self.access.open(name, false).await? {
                    self.show(window).await?;
                }
            }
            Move::FocusWindow(title) => {
                let window = self.access.find_window(title).await?;
                self.show(window.id).await?;
            }
        }
        sleep(self.settle).await;
        Ok(())
    }
}

/// Works on one window through what its app offers to assistive software. The
/// pointer, the keyboard and the window in front stay the user's.
pub struct BackgroundHands {
    access: Arc<Access>,
    place: Mutex<Workplace>,
}

#[derive(Debug, Default)]
struct Workplace {
    window: Option<WindowId>,
    /// The text field that was clicked last.
    typing_into: Option<Element>,
    handed_over: bool,
}

impl BackgroundHands {
    #[must_use]
    pub fn new(access: Arc<Access>) -> Self {
        Self {
            access,
            place: Mutex::default(),
        }
    }

    fn place(&self) -> MutexGuard<'_, Workplace> {
        self.place.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The window to look at. `None` until the first one is known.
    #[must_use]
    pub fn window(&self) -> Option<WindowId> {
        self.place().window
    }

    /// False once the user has allowed the mouse and keyboard.
    #[must_use]
    pub fn in_background(&self) -> bool {
        !self.place().handed_over
    }

    /// Continues in this window.
    pub fn work_in(&self, window: WindowId) {
        let mut place = self.place();
        if place.window != Some(window) {
            place.window = Some(window);
            place.typing_into = None;
        }
    }

    /// The keyboard belongs to the user, so for the task it is where typing
    /// would go.
    pub fn mark_typing(&self, contents: &mut WindowContents) {
        let typing_into = self.place().typing_into.as_ref().map(|field| field.id);
        for element in &mut contents.elements {
            element.focused = Some(element.id) == typing_into;
        }
    }

    async fn click(&self, element: &Element, button: MouseButton, count: u8) -> Result<()> {
        let gesture = match (button, count) {
            (MouseButton::Right, _) => Gesture::ShowMenu,
            (MouseButton::Left, 1) => {
                if is_text(element) {
                    self.access.check(element).await?;
                    self.place().typing_into = Some(element.clone());
                    return Ok(());
                }
                Gesture::Press
            }
            (MouseButton::Left, _) => Gesture::Open,
        };
        self.access.perform(element, gesture).await?;
        self.place().typing_into = None;
        Ok(())
    }
}

fn is_text(element: &Element) -> bool {
    ["text field", "document"].contains(&element.role)
}

#[async_trait::async_trait]
impl Hands for BackgroundHands {
    async fn act(&self, step: &Move) -> Result<()> {
        let typing_into = self.place().typing_into.clone();
        match (step, typing_into) {
            (
                Move::Click {
                    element: Some(element),
                    button,
                    count,
                    ..
                },
                _,
            ) => self.click(element, *button, *count).await?,
            (
                Move::Scroll {
                    element: Some(element),
                    right,
                    down,
                    ..
                },
                _,
            ) => {
                let gesture = Gesture::Scroll {
                    right: *right,
                    down: *down,
                };
                self.access.perform(element, gesture).await?;
            }
            (Move::TypeText(text), Some(field)) => {
                self.access
                    .perform(&field, Gesture::Insert(text.clone()))
                    .await?;
            }
            (Move::PressKeys(keys), Some(field)) if keys == &[Key::Enter] => {
                self.access.perform(&field, Gesture::Confirm).await?;
            }
            (Move::OpenApp(name), _) => {
                if let Some(window) = self.access.open(name, true).await? {
                    self.work_in(window);
                }
            }
            (Move::FocusWindow(title), _) => {
                let window = self.access.find_window(title).await?;
                self.work_in(window.id);
            }
            _ => return Err(PlatformError::NeedsControl),
        }
        sleep(Pace::Normal.settle()).await;
        Ok(())
    }
}

/// Continues a task from the background with the mouse and keyboard.
pub struct HandedOver {
    background: Arc<BackgroundHands>,
    control: Arc<dyn Hands>,
}

impl HandedOver {
    /// `control` uses the mouse and keyboard.
    #[must_use]
    pub fn new(background: Arc<BackgroundHands>, control: Arc<dyn Hands>) -> Self {
        Self {
            background,
            control,
        }
    }
}

#[async_trait::async_trait]
impl Hands for HandedOver {
    async fn act(&self, step: &Move) -> Result<()> {
        let first = {
            let mut place = self.background.place();
            let first = !place.handed_over;
            place.handed_over = true;
            first.then(|| (place.window, place.typing_into.take()))
        };
        if let Some((window, typing_into)) = first {
            let access = &self.background.access;
            if let Some(window) = window {
                access
                    .run(move |platform| platform.apps.bring_to_front(window))
                    .await?;
            }
            // So far this field only had the keyboard in our own books.
            if let (Move::TypeText(_) | Move::PressKeys(_), Some(field)) = (step, typing_into) {
                let field = access.check(&field).await?;
                let click = Move::Click {
                    at: field.bounds.center(),
                    element: Some(field),
                    button: MouseButton::Left,
                    count: 1,
                };
                self.control.act(&click).await?;
            }
        }
        self.control.act(step).await
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn text_is_typed_in_short_pieces() {
        let text = format!("{}\nsecond\n\nlast é", "a".repeat(45));
        let found: Vec<_> = pieces(&text).collect();
        assert_eq!(found.concat(), text);
        assert_eq!(found.len(), 6);
        assert_eq!(found[2], "aaaaa\n");
        assert_eq!(found[4], "\n");
        assert_eq!(pieces("").count(), 0);
    }
}
