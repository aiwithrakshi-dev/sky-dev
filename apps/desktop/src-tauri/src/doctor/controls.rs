//! Clicks, types and reads in a window of our own, where nothing can go wrong.

use std::time::{Duration, Instant};

use serde::Deserialize;
use sky_platform::{Key, MouseButton, Platform, Point, Rect, Which, WindowContents};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::{
    sync::watch,
    time::{sleep, timeout},
};

use super::{CheckError, Item, Report};
use crate::platform::System;

const LABEL: &str = "test-window";
const LOAD_TIMEOUT: Duration = Duration::from_secs(10);
/// A slow computer that is busy with something else takes seconds.
const STEP_TIMEOUT: Duration = Duration::from_secs(8);
/// Letters, an accent, a symbol and another script.
const TEXT: &str = "Sky-Dev 123 é ✓ 你好";
/// Keep these two in step with `TestWindow.tsx`.
const BUTTON_LABEL: &str = "Press me";
const PASSWORD: &str = "never-read-this";
/// Browsers only describe their pages once something asks.
const ATTEMPTS: u32 = 10;

/// What the page in the test window looks like right now. Positions are in
/// the page's own units.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestPage {
    button: Rect,
    field: Rect,
    slider: Rect,
    list: Rect,
    /// The page has the keyboard.
    focused: bool,
    clicks: u32,
    double_clicks: u32,
    text: String,
    slider_value: f64,
    scrolled: f64,
}

pub struct TestPageState(watch::Sender<Option<TestPage>>);

impl Default for TestPageState {
    fn default() -> Self {
        Self(watch::Sender::new(None))
    }
}

#[tauri::command]
pub fn test_page_changed(page: TestPage, state: State<'_, TestPageState>) {
    state.0.send_replace(Some(page));
}

pub(super) async fn check(app: &AppHandle) -> Result<Report, CheckError> {
    app.state::<TestPageState>().0.send_replace(None);
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Sky-Dev Test")
        .inner_size(520.0, 420.0)
        .center()
        .resizable(false)
        .always_on_top(true)
        .build()?;
    let before = System::run(app, |platform| platform.input.pointer()).await;

    let items = Test {
        app,
        window: &window,
        origin: Point::new(0.0, 0.0),
        page: app.state::<TestPageState>().0.subscribe(),
    }
    .run()
    .await;

    // Tidy up even if a step failed.
    let tidied = System::run(app, move |platform| {
        platform.input.release_all()?;
        before.and_then(|pointer| platform.input.move_to(pointer))
    })
    .await;
    window.destroy()?;
    let items = items?;
    tidied?;
    Ok(Report::new(
        items,
        "Sky-Dev can use the mouse and keyboard, and can read what is in a window.",
        "Some steps failed. Leave the mouse and keyboard alone while this runs, then try again.",
    ))
}

struct Test<'a> {
    app: &'a AppHandle,
    window: &'a WebviewWindow,
    /// Where the page starts, in screen units.
    origin: Point,
    page: watch::Receiver<Option<TestPage>>,
}

impl Test<'_> {
    async fn run(mut self) -> Result<Vec<Item>, CheckError> {
        let page = self
            .wait(LOAD_TIMEOUT, |_| true)
            .await
            .ok_or(CheckError::Stopped(
                "The test window took too long to open. Close some apps, then try again.",
            ))?;
        // The page can be ready before the window has stopped moving.
        sleep(Duration::from_millis(500)).await;
        // A Mac uses up the first click on a window that is not in front.
        self.window.set_focus()?;
        self.require_keyboard().await?;
        self.origin = self.find_origin().await?;

        let button = self.on_screen(page.button.center())?;
        let mut items = vec![self.click(button).await?];
        items.push(self.double_click(button).await?);
        items.push(self.type_text(page.field.center()).await?);
        items.push(self.replace_text().await?);
        items.push(self.scroll(page.list.center()).await?);
        items.push(self.drag(page.slider).await?);
        items.extend(self.read(button).await?);
        Ok(items)
    }

    async fn click(&mut self, button: Point) -> Result<Item, CheckError> {
        self.input(move |platform| {
            platform.input.move_to(button)?;
            platform.input.click(MouseButton::Left, 1)
        })
        .await?;
        let start = Instant::now();
        let clicked = self.wait(STEP_TIMEOUT, |page| page.clicks == 1).await;
        let landed = System::run(self.app, |platform| platform.input.pointer()).await?;
        let on_target = (landed.x - button.x).abs() <= 1.0 && (landed.y - button.y).abs() <= 1.0;
        Ok(match clicked {
            Some(_) if on_target => Item::new(
                "Click",
                true,
                format!("Noticed after {} ms", start.elapsed().as_millis()),
            ),
            Some(_) => Item::new("Click", false, "The pointer was off target"),
            None => Item::new("Click", false, "The button did not notice"),
        })
    }

    async fn double_click(&mut self, button: Point) -> Result<Item, CheckError> {
        // Let the system forget the first click.
        sleep(Duration::from_millis(700)).await;
        self.input(move |platform| {
            platform.input.move_to(button)?;
            platform.input.click(MouseButton::Left, 2)
        })
        .await?;
        self.outcome("Double click", |page| page.double_clicks == 1)
            .await
    }

    async fn type_text(&mut self, field: Point) -> Result<Item, CheckError> {
        let field = self.on_screen(field)?;
        self.input(move |platform| {
            platform.input.move_to(field)?;
            platform.input.click(MouseButton::Left, 1)
        })
        .await?;
        sleep(Duration::from_millis(200)).await;
        self.require_keyboard().await?;
        self.input(|platform| platform.input.type_text(TEXT))
            .await?;
        self.outcome("Type text", |page| page.text == TEXT).await
    }

    async fn replace_text(&mut self) -> Result<Item, CheckError> {
        let command = if cfg!(target_os = "macos") {
            Key::Meta
        } else {
            Key::Control
        };
        self.require_keyboard().await?;
        self.input(move |platform| {
            platform.input.press_keys(&[command, Key::Char('a')])?;
            std::thread::sleep(Duration::from_millis(100));
            platform.input.type_text("ok")
        })
        .await?;
        self.outcome("Select all and replace", |page| page.text == "ok")
            .await
    }

    async fn scroll(&mut self, list: Point) -> Result<Item, CheckError> {
        let list = self.on_screen(list)?;
        self.input(move |platform| {
            platform.input.move_to(list)?;
            platform.input.scroll(0, 2)
        })
        .await?;
        self.outcome("Scroll", |page| page.scrolled > 0.0).await
    }

    async fn drag(&mut self, slider: Rect) -> Result<Item, CheckError> {
        let middle = slider.y + slider.height / 2.0;
        // The handle starts at the left end.
        let from = self.on_screen(Point::new(slider.x + 8.0, middle))?;
        let to = self.on_screen(Point::new(slider.x + slider.width - 4.0, middle))?;
        self.input(move |platform| {
            let input = &platform.input;
            input.move_to(from)?;
            input.press_button(MouseButton::Left)?;
            for step in 1..=10 {
                let done = f64::from(step) / 10.0;
                std::thread::sleep(Duration::from_millis(15));
                input.move_to(Point::new(
                    from.x + (to.x - from.x) * done,
                    from.y + (to.y - from.y) * done,
                ))?;
            }
            input.release_button(MouseButton::Left)
        })
        .await?;
        self.outcome("Drag", |page| page.slider_value >= 95.0).await
    }

    async fn read(&self, button: Point) -> Result<[Item; 2], CheckError> {
        let mut attempts = 0;
        let (contents, elapsed) = loop {
            let (contents, elapsed) = System::run(self.app, |platform| {
                let start = Instant::now();
                let contents = platform.accessibility.read(Which::InFront)?;
                Ok((contents, start.elapsed()))
            })
            .await?;
            attempts += 1;
            if attempts == ATTEMPTS || contents.elements.iter().any(|element| element.secure) {
                break (contents, elapsed);
            }
            sleep(Duration::from_millis(300)).await;
        };
        let hidden = hides_password(&contents);
        Ok([
            Item::new(
                "Find a button by name",
                finds_button(&contents, button),
                format!(
                    "Read {} controls in {} ms",
                    contents.elements.len(),
                    elapsed.as_millis()
                ),
            ),
            Item::new(
                "Leave passwords alone",
                hidden,
                if hidden {
                    "Found the password field without reading it"
                } else {
                    "The password field was not found, or its contents were read"
                },
            ),
        ])
    }

    /// Typing goes to whichever window has the keyboard, so make sure it is
    /// ours. The page knows best: once it has the keyboard, the window around
    /// it reports that it does not.
    async fn require_keyboard(&mut self) -> Result<(), CheckError> {
        match self.wait(STEP_TIMEOUT, |page| page.focused).await {
            Some(_) => Ok(()),
            None => Err(CheckError::Stopped(
                "Another window took the keyboard, so Sky-Dev stopped before typing. Try again.",
            )),
        }
    }

    /// Reports whether the page changes as expected.
    async fn outcome(
        &mut self,
        label: &str,
        expected: impl Fn(&TestPage) -> bool,
    ) -> Result<Item, CheckError> {
        let start = Instant::now();
        Ok(match self.wait(STEP_TIMEOUT, expected).await {
            Some(_) => Item::new(
                label,
                true,
                format!("Noticed after {} ms", start.elapsed().as_millis()),
            ),
            None => Item::new(label, false, "The test window did not react"),
        })
    }

    async fn input(
        &self,
        work: impl FnOnce(&Platform) -> sky_platform::Result<()> + Send + 'static,
    ) -> Result<(), CheckError> {
        Ok(System::run(self.app, work).await?)
    }

    async fn wait(
        &mut self,
        limit: Duration,
        expected: impl Fn(&TestPage) -> bool,
    ) -> Option<TestPage> {
        let matching = self
            .page
            .wait_for(|page| page.as_ref().is_some_and(&expected));
        timeout(limit, matching).await.ok()?.ok()?.clone()
    }

    async fn find_origin(&self) -> Result<Point, CheckError> {
        if cfg!(windows) {
            let corner = self.window.inner_position()?;
            return Ok(Point::new(corner.x.into(), corner.y.into()));
        }
        // On macOS that leaves out the title bar, so the page itself is asked.
        for _ in 0..ATTEMPTS {
            let contents = System::run(self.app, |platform| {
                platform.accessibility.read(Which::InFront)
            })
            .await?;
            let page = contents
                .elements
                .iter()
                .find(|element| element.role == "document");
            if let Some(page) = page {
                return Ok(Point::new(page.bounds.x, page.bounds.y));
            }
            sleep(Duration::from_millis(300)).await;
        }
        Err(CheckError::Stopped(
            "macOS did not say where the test window is. Close some apps, then try again.",
        ))
    }

    /// Where a position in the page is on the screen. Windows counts in
    /// pixels, macOS in the page's own units.
    fn on_screen(&self, position: Point) -> Result<Point, CheckError> {
        let scale = if cfg!(windows) {
            self.window.scale_factor()?
        } else {
            1.0
        };
        Ok(Point::new(
            self.origin.x + position.x * scale,
            self.origin.y + position.y * scale,
        ))
    }
}

fn finds_button(contents: &WindowContents, button: Point) -> bool {
    contents.elements.iter().any(|element| {
        element.role == "button" && element.label == BUTTON_LABEL && element.bounds.contains(button)
    })
}

fn hides_password(contents: &WindowContents) -> bool {
    let found = contents.elements.iter().any(|element| element.secure);
    let leaked = contents.elements.iter().any(|element| {
        element.label.contains(PASSWORD)
            || element
                .value
                .as_ref()
                .is_some_and(|value| value.contains(PASSWORD))
    });
    found && !leaked
}
