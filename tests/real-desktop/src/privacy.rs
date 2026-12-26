//! Private mode and the list of hidden apps, in real pictures. No pretend
//! computer can tell what the real one shows, and where.

use std::{
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

use sky_platform::{
    Display, Frame, HIDDEN, Key, OpenWindow, Platform, PlatformError, Point, Rect, Sight, Which,
    set_sight,
};

use crate::{
    guide::SETTLE,
    tasks::{EDITOR, expect},
};

pub const NAME: &str = "See one app only, and never a hidden one";

const MAC: bool = cfg!(target_os = "macos");
const BLACK: [u8; 3] = [0; 3];
/// Starts slowly on a machine that has never done it.
const TIME_TO_OPEN: Duration = Duration::from_secs(40);

/// Expects the editor to be open, and something else as well.
pub fn check(platform: &Platform) -> Result<(), String> {
    let checked = Eyes::open(platform).and_then(|eyes| {
        eyes.check_apps()?;
        if MAC {
            eyes.check_system("the search", &[Key::Meta, Key::Space])?;
        } else {
            eyes.check_system("the search", &[Key::Meta])?;
            eyes.check_system("the overview", &[Key::Meta, Key::Tab])?;
        }
        eyes.check_overlays()
    });
    set_sight(Sight::default());
    checked
}

struct Eyes<'a> {
    platform: &'a Platform,
    editor: OpenWindow,
    /// Of another app.
    other: OpenWindow,
    display: Display,
    /// In the page of the editor, beside the text.
    place: Point,
}

fn text(error: PlatformError) -> String {
    error.to_string()
}

fn only(app: &str) -> Sight {
    Sight {
        only: Some(app.to_owned()),
        ..Sight::default()
    }
}

fn without(app: &str) -> Sight {
    Sight {
        hidden: vec![app.to_owned()],
        ..Sight::default()
    }
}

/// What a picture shows at a position on the screen.
fn at(picture: &Frame, place: Point) -> Option<[u8; 3]> {
    let there = picture.map().to_frame(place)?;
    picture.pixel(there.x as u32, there.y as u32)
}

fn is_like(one: Option<[u8; 3]>, other: Option<[u8; 3]>) -> bool {
    const NOISE: u8 = 24;
    one.zip(other).is_some_and(|(one, other)| {
        one.iter()
            .zip(other)
            .all(|(one, other)| one.abs_diff(other) <= NOISE)
    })
}

/// How much of a picture is black.
fn blackness(picture: &Frame) -> f64 {
    let (width, height) = picture.size();
    let rows = (0..height).step_by(7);
    let some = rows.flat_map(|y| (0..width).step_by(7).map(move |x| (x, y)));
    let (black, all) = some.fold((0_u32, 0_u32), |(black, all), (x, y)| {
        let is_black = picture.pixel(x, y) == Some(BLACK);
        (black + u32::from(is_black), all + 1)
    });
    f64::from(black) / f64::from(all)
}

impl<'a> Eyes<'a> {
    fn open(platform: &'a Platform) -> Result<Self, String> {
        let windows = platform.apps.windows().map_err(text)?;
        let is_editor = |window: &&OpenWindow| {
            [&window.app, &window.title]
                .iter()
                .any(|name| name.to_lowercase().contains(&EDITOR.to_lowercase()))
        };
        let editor = windows.iter().find(is_editor);
        let editor = editor.ok_or("the editor is not open")?;
        let other = windows.iter().find(|window| window.app != editor.app);
        let other = other.ok_or("nothing else is open")?;
        platform.apps.bring_to_front(editor.id).map_err(text)?;
        thread::sleep(SETTLE);

        let seen = platform.accessibility.read(Which::InFront).map_err(text)?;
        let is_page = |role| ["document", "text field"].contains(&role);
        let page = seen.elements.iter().find(|element| is_page(element.role));
        let page = page.ok_or("the editor has no page")?.bounds;
        let displays = platform.capture.displays().map_err(text)?;
        let display = displays
            .into_iter()
            .find(|display| display.bounds.contains(page.center()))
            .ok_or("the page is on no display")?;
        Ok(Self {
            platform,
            editor: editor.clone(),
            other: other.clone(),
            display,
            place: Point::new(page.x + page.width * 0.9, page.y + page.height * 0.7),
        })
    }

    fn to_front(&self, window: &OpenWindow) -> Result<(), String> {
        let apps = &self.platform.apps;
        apps.bring_to_front(window.id).map_err(text)?;
        thread::sleep(SETTLE);
        Ok(())
    }

    fn look(&self, name: &str, sight: Sight) -> Result<Frame, String> {
        set_sight(sight);
        let start = Instant::now();
        let picture = self.platform.capture.capture(&self.display);
        let picture = picture.map_err(text)?;
        println!(
            "  {name}: {:.0} percent black, {:?} at the place, {} ms",
            blackness(&picture) * 100.0,
            at(&picture, self.place),
            start.elapsed().as_millis()
        );
        Ok(picture)
    }

    fn check_apps(&self) -> Result<(), String> {
        let (apps, app) = (&self.platform.apps, self.editor.app.as_str());
        let open = apps.open_apps().map_err(text)?;
        println!("  to choose from: {open:?}");
        expect(open.contains(&self.editor.app), "it cannot be chosen")?;

        let is_black = |picture: &Frame| at(picture, self.place) == Some(BLACK);
        let all = self.look("everything", Sight::default())?;
        expect(!is_black(&all), "the page is black without private mode")?;
        let private = self.look("private", only(app))?;
        expect(!is_black(&private), "the only app is black")?;
        expect(
            blackness(&private) > blackness(&all) + 0.1,
            "the rest can still be seen",
        )?;
        let hidden = self.look("hidden", without(app))?;
        expect(is_black(&hidden), "a hidden app can be seen")?;
        // Most people have several large windows on top of each other.
        let covered = self.look("covered", without(&self.other.app))?;
        expect(
            is_like(at(&covered, self.place), at(&all, self.place)),
            "a hidden app covers the one in front of it",
        )?;

        // Nothing of the others is read or listed either.
        set_sight(only(app));
        let listed = apps.windows().map_err(text)?;
        println!("  listed: {listed:?}");
        expect(
            !listed.is_empty() && listed.iter().all(|window| window.app == app),
            "another app is listed",
        )?;
        self.to_front(&self.other)?;
        let there = self.platform.accessibility.read(Which::InFront);
        let there = there.map_err(text)?;
        println!("  read in front: {:?} {:?}", there.app, there.title);
        expect(
            there.app == HIDDEN && there.title == HIDDEN && there.elements.is_empty(),
            "another app was read",
        )?;
        self.to_front(&self.editor)
    }

    /// What the system itself shows over every app is not of the only one, and
    /// leaves no black hole in it.
    fn check_system(&self, name: &str, keys: &[Key]) -> Result<(), String> {
        let app = self.editor.app.as_str();
        let input = &self.platform.input;
        println!("  {name}:");
        let before = self.look("before", Sight::default())?;
        let private_before = self.look("the same, private", only(app))?;
        input.press_keys(keys).map_err(text)?;
        thread::sleep(3 * SETTLE);
        let open = self.look("open", Sight::default());
        // Where there is something of it.
        let search = self.platform.accessibility.read(Which::InFront);
        let private = self.look("open, private", only(app));
        let covered = self.look("open, the other app hidden", without(&self.other.app));
        input.press_keys(&[Key::Escape]).map_err(text)?;
        thread::sleep(SETTLE);
        let (open, private, covered) = (open?, private?, covered?);

        let (mut new, mut seen) = (0, 0);
        for control in search.map_err(text)?.elements {
            let area: Rect = control.bounds;
            for part in 0..25 {
                let place = Point::new(
                    area.x + area.width * (f64::from(part % 5) + 0.5) / 5.0,
                    area.y + area.height * (f64::from(part / 5) + 0.5) / 5.0,
                );
                if is_like(at(&open, place), at(&before, place)) {
                    continue;
                }
                new += 1;
                let shown = at(&private, place);
                let is_the_app = shown == Some(BLACK) || is_like(shown, at(&private_before, place));
                if !is_the_app && is_like(shown, at(&open, place)) {
                    seen += 1;
                }
            }
        }
        println!("  {seen} of {new} places of it can be seen");
        // The app itself looks a little different without the keyboard.
        expect(
            seen * 20 <= new,
            format!("{name} can be seen in private mode"),
        )?;
        for picture in [private, covered] {
            expect(
                at(&picture, self.place) != Some(BLACK),
                format!("{name} makes the app black"),
            )?;
        }
        Ok(())
    }

    /// Other programs draw over everything, often nothing that can be seen.
    fn check_overlays(&self) -> Result<(), String> {
        // A Mac puts pictures together from the windows that may be seen.
        if MAC {
            return Ok(());
        }
        let before = self.look("before the overlay", Sight::default())?;
        let page = at(&before, self.place);
        for (kind, is_overlay) in [("SizableToolWindow", true), ("Sizable", false)] {
            let mut other = self.other_program(kind, if is_overlay { "0.5" } else { "1" })?;
            let looked = self.look_with_another(page);
            other.kill().map_err(|error| error.to_string())?;
            other.wait().map_err(|error| error.to_string())?;
            thread::sleep(SETTLE);
            for picture in looked? {
                let shown = at(&picture, self.place);
                let expected = if is_overlay { page } else { Some(BLACK) };
                expect(
                    is_like(shown, expected),
                    format!("{kind} over the page: {shown:?} instead of {expected:?}"),
                )?;
            }
        }
        Ok(())
    }

    /// In private mode, and without the other program, once that one is there.
    fn look_with_another(&self, page: Option<[u8; 3]>) -> Result<[Frame; 2], String> {
        let start = Instant::now();
        while is_like(
            at(&self.look("waiting", Sight::default())?, self.place),
            page,
        ) {
            expect(start.elapsed() < TIME_TO_OPEN, "nothing came up")?;
            thread::sleep(SETTLE);
        }
        // By now it does not fade in any more.
        thread::sleep(SETTLE);
        Ok([
            self.look("private", only(&self.editor.app))?,
            self.look("the other is hidden", without("powershell"))?,
        ])
    }

    /// Another program that shows a red window over the page.
    fn other_program(&self, kind: &str, opacity: &str) -> Result<Child, String> {
        const SIZE: f64 = 160.0;
        let (x, y) = (self.place.x - SIZE / 2.0, self.place.y - SIZE / 2.0);
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
             $form = New-Object System.Windows.Forms.Form; \
             $form.FormBorderStyle = '{kind}'; \
             $form.StartPosition = 'Manual'; \
             $form.Location = New-Object System.Drawing.Point({x:.0}, {y:.0}); \
             $form.Size = New-Object System.Drawing.Size({SIZE:.0}, {SIZE:.0}); \
             $form.BackColor = 'Red'; $form.Opacity = {opacity}; \
             $form.TopMost = $true; $form.ShowInTaskbar = $false; \
             [System.Windows.Forms.Application]::Run($form)"
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .spawn()
            .map_err(|error| error.to_string())
    }
}
