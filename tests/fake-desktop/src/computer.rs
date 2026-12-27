use std::{
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use sky_platform::{
    Accessibility, Apps, Capture, Display, Element, Frame, Gesture, Input, Key, MouseButton,
    OpenWindow, Permission, PermissionStatus, Permissions, Platform, PlatformError, Point,
    Presence, Rect, Result, Speech, UserEvent, Watch, Watching, Which, WindowContents, WindowId,
};

/// A computer that writes down everything that is done to it.
#[derive(Clone, Default)]
pub struct FakeComputer(Arc<Mutex<Computer>>);

#[derive(Default)]
pub struct Computer {
    /// Front to back.
    pub windows: Vec<OpenWindow>,
    /// Sky-Dev's own panel is in front of them.
    pub ours_in_front: bool,
    /// Where a window of Sky-Dev lies over everything.
    pub ours: Option<Rect>,
    pub controls: Vec<Element>,
    /// Where a click reaches a control whose middle is covered.
    pub in_sight: Option<Point>,
    /// Lies over all of them.
    pub on_top: Option<Element>,
    /// The app of this window does not answer.
    pub busy: Option<WindowId>,
    /// The user opens this one while an app starts.
    pub opened_by_user: Option<OpenWindow>,
    /// The next app that is opened has this window already, under a name that
    /// nobody knows it by.
    pub is_open_already: Option<WindowId>,
    /// How long an app takes to start, if it is not the usual moment.
    pub start_takes: Option<Duration>,
    starting: Option<Starting>,
    pub pointer: Option<Point>,
    /// A password field has the keyboard.
    pub typing_is_secret: bool,
    /// The app offers nothing to assistive software.
    pub silent_app: bool,
    /// How long it takes to say something aloud.
    pub speech_takes: Duration,
    /// It has no voice.
    pub mute: bool,
    /// Only somebody who knows the password can use it.
    pub locked: bool,
    /// The displays are off.
    pub dark: bool,
    /// Only what reached the mouse and the keyboard.
    pub input: Vec<String>,
    /// Everything else.
    pub done: Vec<String>,
}

/// An app that has started and has no window yet.
struct Starting {
    app: OpenWindow,
    ready_at: tokio::time::Instant,
    /// The one that it has open already.
    window: Option<WindowId>,
}

impl FakeComputer {
    pub fn state(&self) -> MutexGuard<'_, Computer> {
        let mut state = self.0.lock().unwrap();
        let now = tokio::time::Instant::now();
        let ready = state.starting.take_if(|app| app.ready_at <= now);
        if let Some(Starting { app, window, .. }) = ready {
            match window {
                Some(window) => state.windows.sort_by_key(|known| known.id != window),
                None => state.windows.push(Self::window(99, &app.app, "Untitled")),
            }
        }
        state
    }

    pub fn platform(&self) -> Arc<Platform> {
        Arc::new(Platform {
            capture: Box::new(self.clone()),
            input: Box::new(self.clone()),
            accessibility: Box::new(self.clone()),
            apps: Box::new(self.clone()),
            permissions: Box::new(self.clone()),
            watch: Box::new(self.clone()),
            speech: Box::new(self.clone()),
            presence: Box::new(self.clone()),
        })
    }

    pub fn window(id: u64, app: &str, title: &str) -> OpenWindow {
        OpenWindow {
            id: WindowId(id),
            app: app.to_owned(),
            title: title.to_owned(),
        }
    }

    pub fn control(id: u32, role: &'static str, label: &str) -> Element {
        Element {
            id,
            role,
            label: label.to_owned(),
            value: None,
            bounds: Rect::new(100.0, 100.0 * f64::from(id), 80.0, 20.0),
            enabled: true,
            focused: false,
            on: None,
            secure: false,
        }
    }

    fn input(&self, what: impl Into<String>) -> Result<()> {
        self.state().input.push(what.into());
        Ok(())
    }
}

impl Input for FakeComputer {
    fn pointer(&self) -> Result<Point> {
        Ok(self.state().pointer.unwrap_or(Point::new(0.0, 0.0)))
    }

    fn move_to(&self, to: Point) -> Result<()> {
        self.input(format!("move {},{}", to.x, to.y))
    }

    fn press_button(&self, _: MouseButton) -> Result<()> {
        self.input("press")
    }

    fn release_button(&self, _: MouseButton) -> Result<()> {
        self.input("release")
    }

    fn click(&self, button: MouseButton, count: u8) -> Result<()> {
        self.input(format!("click {button:?} {count}"))
    }

    fn scroll(&self, right: i32, down: i32) -> Result<()> {
        self.input(format!("scroll {right},{down}"))
    }

    fn press_keys(&self, keys: &[Key]) -> Result<()> {
        self.input(format!("keys {keys:?}"))
    }

    /// Takes a moment, as it does on a real computer.
    fn type_text(&self, text: &str) -> Result<()> {
        thread::sleep(Duration::from_millis(5));
        self.input(format!("type {text}"))
    }

    fn release_all(&self) -> Result<()> {
        self.input("release all")
    }
}

impl Accessibility for FakeComputer {
    fn read(&self, which: Which) -> Result<WindowContents> {
        let state = self.state();
        let window = match which {
            Which::Window(id) => state.windows.iter().find(|window| window.id == id),
            _ => state.windows.first(),
        };
        let window = window.ok_or(PlatformError::NoWindow)?;
        if state.busy == Some(window.id) {
            return Err(PlatformError::TimedOut("Reading the window"));
        }
        Ok(WindowContents {
            window: window.id,
            app: window.app.clone(),
            title: window.title.clone(),
            elements: state.controls.clone(),
            secrets: Vec::new(),
        })
    }

    fn read_at(&self, point: Point) -> Result<WindowContents> {
        let mut contents = self.read(Which::InFront)?;
        let on_top = self.state().on_top.clone();
        if let Some(on_top) = on_top {
            contents.elements = vec![on_top];
            return Ok(contents);
        }
        contents
            .elements
            .retain(|element| element.bounds.contains(point));
        Ok(contents)
    }

    fn blocked_windows(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn check(&self, control: u32) -> Result<Element> {
        self.state()
            .controls
            .iter()
            .find(|element| element.id == control)
            .cloned()
            .ok_or(PlatformError::ControlGone)
    }

    fn place_in_sight(&self, control: u32) -> Result<Option<Point>> {
        let bounds = self.check(control)?.bounds;
        let state = self.state();
        let is_covered = state.on_top.is_some();
        Ok((!is_covered).then(|| state.in_sight.unwrap_or(bounds.center())))
    }

    fn typing_is_secret(&self) -> Result<bool> {
        Ok(self.state().typing_is_secret)
    }

    fn perform(&self, control: u32, gesture: &Gesture) -> Result<()> {
        let mut state = self.state();
        if state.silent_app {
            return Err(PlatformError::NeedsControl);
        }
        state.done.push(format!("{control}: {gesture:?}"));
        Ok(())
    }
}

impl Apps for FakeComputer {
    fn windows(&self) -> Result<Vec<OpenWindow>> {
        Ok(self.state().windows.clone())
    }

    fn ours_in_front(&self) -> Result<bool> {
        Ok(self.state().ours_in_front)
    }

    fn ours_at(&self, point: Point) -> Result<Option<bool>> {
        let ours = self.state().ours;
        Ok(Some(ours.is_some_and(|place| place.contains(point))))
    }

    fn front(&self) -> Result<Option<OpenWindow>> {
        let state = self.state();
        // The app itself is there first.
        let starting = state.starting.as_ref().map(|starting| &starting.app);
        let front = starting.or(state.windows.first());
        Ok(front.filter(|_| !state.ours_in_front).cloned())
    }

    fn bring_to_front(&self, window: WindowId) -> Result<()> {
        let mut state = self.state();
        state.ours_in_front = false;
        state.windows.sort_by_key(|known| known.id != window);
        state.done.push(format!("front {}", window.0));
        Ok(())
    }

    fn open(&self, name: &str, quietly: bool) -> Result<()> {
        if name == "Nothing" {
            return Err(PlatformError::NoSuchApp(name.to_owned()));
        }
        let mut state = self.state();
        state.done.push(format!("open {name} {quietly}"));
        let of_the_user = state.opened_by_user.take();
        state.windows.extend(of_the_user);
        let takes = state.start_takes.unwrap_or(Duration::from_millis(300));
        state.starting = Some(Starting {
            app: Self::window(0, name, ""),
            ready_at: tokio::time::Instant::now() + takes,
            window: state.is_open_already.take(),
        });
        Ok(())
    }
}

impl Capture for FakeComputer {
    fn displays(&self) -> Result<Vec<Display>> {
        Ok(Vec::new())
    }

    fn capture(&self, _: &Display) -> Result<Frame> {
        Err(PlatformError::DisplayGone)
    }

    fn capture_window(&self, window: WindowId) -> Result<Frame> {
        self.state().done.push(format!("picture of {}", window.0));
        Err(PlatformError::NoWindow)
    }
}

impl Permissions for FakeComputer {
    fn list(&self) -> Vec<PermissionStatus> {
        Vec::new()
    }

    fn request(&self, _: Permission) -> Result<()> {
        Ok(())
    }
}

impl Watch for FakeComputer {
    fn start(&self, _: Box<dyn Fn(UserEvent) + Send>) -> Result<Box<dyn Watching>> {
        struct Never;
        impl Watching for Never {}
        Ok(Box::new(Never))
    }
}

impl Presence for FakeComputer {
    fn is_locked(&self) -> bool {
        self.state().locked
    }

    fn is_dark(&self) -> bool {
        self.state().dark
    }
}

impl Speech for FakeComputer {
    fn voice(&self, text: &str, language: &str, stop: &AtomicBool) -> Result<Vec<i16>> {
        let takes = {
            let mut state = self.state();
            if state.mute {
                return Err(PlatformError::NoVoice(
                    "there is no voice. Add one in the settings of your computer".to_owned(),
                ));
            }
            state.done.push(if language == "en" {
                format!("say {text}")
            } else {
                format!("say in {language}: {text}")
            });
            state.speech_takes
        };
        let started = Instant::now();
        while started.elapsed() < takes {
            if stop.load(Ordering::Relaxed) {
                self.state().done.push("hush".to_owned());
                return Ok(Vec::new());
            }
            thread::sleep(Duration::from_millis(5));
        }
        // As many samples as there are letters.
        Ok(vec![1; text.chars().count()])
    }
}
