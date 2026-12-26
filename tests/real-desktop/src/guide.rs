//! What a guide asks the system while it waits for the user. No pretend
//! computer can tell whether the real one answers like this.

use std::{thread, time::Duration};

use sky_platform::{
    HIDDEN, Key, OpenWindow, Platform, PlatformError, Point, Sight, Which, set_sight,
};

use crate::tasks::{EDITOR, expect};

pub const NAME: &str = "Follow a control while the user works";

/// Windows need a moment to come to the front.
const SETTLE: Duration = Duration::from_millis(700);

/// Expects the editor to be open, and something else as well.
pub fn check(platform: &Platform) -> Result<(), String> {
    let (apps, controls) = (&platform.apps, &platform.accessibility);
    let text = |error: PlatformError| error.to_string();
    let to_front = |window: &OpenWindow| {
        apps.bring_to_front(window.id).map_err(text)?;
        thread::sleep(SETTLE);
        let front = apps.front().map_err(text)?;
        println!("  in front: {front:?}");
        expect(
            front.is_some_and(|front| front.id == window.id),
            format!("{} did not come to the front", window.title),
        )
    };
    let windows = apps.windows().map_err(text)?;
    let is_editor = |window: &&OpenWindow| {
        [&window.app, &window.title]
            .iter()
            .any(|name| name.to_lowercase().contains(&EDITOR.to_lowercase()))
    };
    let editor = windows
        .iter()
        .find(is_editor)
        .ok_or("the editor is not open")?;
    let other = windows
        .iter()
        .find(|window| window.app != editor.app)
        .ok_or("nothing else is open")?;

    to_front(editor)?;
    let seen = controls.read(Which::BehindOurs).map_err(text)?;
    let page = seen
        .elements
        .iter()
        .find(|element| ["document", "text field"].contains(&element.role))
        .ok_or("the editor has no page")?;
    println!("  marked: [{}] {} {:?}", page.id, page.role, page.bounds);
    let in_sight = || controls.place_in_sight(page.id).map_err(text);
    expect(
        in_sight()?.is_some(),
        "the page is in front and cannot be seen",
    )?;
    let there = controls.read_at(page.bounds.center()).map_err(text)?;
    println!("  at its middle: {:?}", there.elements);
    expect(
        there.elements.iter().any(|element| element.id == page.id),
        "something else is at the middle of the page",
    )?;

    // They answer a message, and come back.
    controls.keep(&[page.id]).map_err(text)?;
    to_front(other)?;
    let elsewhere = controls.read(Which::BehindOurs).map_err(text)?;
    expect(
        elsewhere.elements.iter().all(|other| other.id != page.id),
        "two controls have the same number",
    )?;
    println!(
        "  behind {:?}, it is in sight: {:?}",
        other.title,
        in_sight()
    );
    let meanwhile = controls.check(page.id).map_err(text)?;
    expect(meanwhile.role == page.role, "the page has changed")?;
    to_front(editor)?;
    expect(in_sight()?.is_some(), "the page is not found again")?;
    controls.keep(&[]).map_err(text)
}

pub const SEARCH: &str = "Look into the search of the system";

/// The Start menu and Spotlight lie over the app in front. A Mac goes on calling
/// that app the one in front, and Windows draws nothing over the Start menu.
pub fn check_search(platform: &Platform) -> Result<(), String> {
    const MAC: bool = cfg!(target_os = "macos");
    let text = |error: PlatformError| error.to_string();
    let keys: &[Key] = if MAC {
        &[Key::Meta, Key::Space]
    } else {
        &[Key::Meta]
    };
    let looks = || -> Result<(String, bool, bool), String> {
        thread::sleep(3 * SETTLE);
        let front = platform.apps.front().map_err(text)?;
        let hides = platform.apps.front_hides_drawings().map_err(text)?;
        let seen = platform.accessibility.read(Which::InFront).map_err(text)?;
        let field = seen.elements.iter().find(|element| element.focused);
        println!("  in front: {front:?}, hides drawings: {hides}");
        println!("  read: {} {:?}, keyboard: {field:?}", seen.app, seen.title);
        let app = front.map(|front| front.app).unwrap_or_default();
        expect(
            app == seen.app,
            format!("{app} is in front, and {} was read", seen.app),
        )?;
        Ok((
            app,
            hides,
            field.is_some_and(|field| field.role == "text field"),
        ))
    };
    let (before, hides, _) = looks()?;
    expect(!hides, format!("{before} hides what is drawn"))?;
    platform.input.press_keys(keys).map_err(text)?;
    let opened = looks();
    platform.input.press_keys(&[Key::Escape]).map_err(text)?;
    let (after, _, _) = looks()?;
    let (search, hides, can_type) = opened?;
    let is_it = if MAC {
        search == "Spotlight" && can_type
    } else {
        ["SearchHost", "StartMenuExperienceHost"].contains(&search.as_str())
    };
    expect(is_it, format!("{search} came up"))?;
    expect(
        hides != MAC,
        format!("{search} hides what is drawn: {hides}"),
    )?;
    expect(after != search, format!("{search} is still there"))
}

pub const DESKTOPS: &str = "Tell a window that was closed from one on another desktop";

/// A guide waits for someone who has gone to another desktop, and not for a
/// window that was closed. Expects the editor to be open.
pub fn check_desktops(platform: &Platform) -> Result<(), String> {
    const MAC: bool = cfg!(target_os = "macos");
    let apps = &platform.apps;
    let text = |error: PlatformError| error.to_string();
    let press = |keys: &[Key]| {
        platform.input.press_keys(keys).map_err(text)?;
        thread::sleep(3 * SETTLE);
        Ok::<(), String>(())
    };
    let is_editor = |window: &&OpenWindow| {
        [&window.app, &window.title]
            .iter()
            .any(|name| name.to_lowercase().contains(&EDITOR.to_lowercase()))
    };
    let known = apps.windows().map_err(text)?;
    let editor = known.iter().find(is_editor);
    let editor = editor.ok_or("the editor is not open")?;
    apps.bring_to_front(editor.id).map_err(text)?;
    thread::sleep(SETTLE);
    press(if MAC {
        &[Key::Meta, Key::Char('n')]
    } else {
        &[Key::Control, Key::Shift, Key::Char('n')]
    })?;
    let open = apps.windows().map_err(text)?;
    let fresh = open
        .iter()
        .find(|window| !known.iter().any(|known| known.id == window.id))
        .ok_or("the editor did not open another window")?;
    // Whether it is listed, and whether it is on another desktop.
    let looks = || -> Result<(bool, bool), String> {
        let open = apps.windows().map_err(text)?;
        let is_listed = open.iter().any(|window| window.id == fresh.id);
        let is_away = apps.is_on_another_desktop(fresh.id).map_err(text)?;
        println!("  listed: {is_listed}, on another desktop: {is_away}");
        Ok((is_listed, is_away))
    };
    expect(looks()? == (true, false), "it is not here")?;
    // Nothing on a Mac makes another desktop at the press of a key.
    if !MAC {
        press(&[Key::Meta, Key::Control, Key::Char('d')])?;
        let away = looks();
        press(&[Key::Meta, Key::Control, Key::F(4)])?;
        expect(away? == (false, true), "it was not left behind")?;
        expect(looks()? == (true, false), "it did not come back")?;
    }
    apps.bring_to_front(fresh.id).map_err(text)?;
    thread::sleep(SETTLE);
    press(if MAC {
        &[Key::Meta, Key::Char('w')]
    } else {
        &[Key::Alt, Key::F(4)]
    })?;
    expect(looks()? == (false, false), "it was not closed")
}

pub const PRIVATE: &str = "See one app only, and never a hidden one";

/// Private mode and the list of hidden apps, in real pictures. Expects the editor
/// to be open, and something else as well.
pub fn check_private(platform: &Platform) -> Result<(), String> {
    let checked = check_sight(platform);
    set_sight(Sight::default());
    checked
}

fn check_sight(platform: &Platform) -> Result<(), String> {
    let (apps, controls) = (&platform.apps, &platform.accessibility);
    let text = |error: PlatformError| error.to_string();
    let to_front = |window: &OpenWindow| {
        apps.bring_to_front(window.id).map_err(text)?;
        thread::sleep(SETTLE);
        Ok::<(), String>(())
    };
    let windows = apps.windows().map_err(text)?;
    let is_editor = |window: &&OpenWindow| {
        [&window.app, &window.title]
            .iter()
            .any(|name| name.to_lowercase().contains(&EDITOR.to_lowercase()))
    };
    let editor = windows.iter().find(is_editor);
    let editor = editor.ok_or("the editor is not open")?;
    let other = windows.iter().find(|window| window.app != editor.app);
    let other = other.ok_or("nothing else is open")?;
    let open = apps.open_apps().map_err(text)?;
    println!("  to choose from: {open:?}");
    expect(open.contains(&editor.app), "the editor cannot be chosen")?;

    to_front(editor)?;
    let seen = controls.read(Which::InFront).map_err(text)?;
    let page = seen
        .elements
        .iter()
        .find(|element| ["document", "text field"].contains(&element.role))
        .ok_or("the editor has no page")?;
    let displays = platform.capture.displays().map_err(text)?;
    let display = displays
        .iter()
        .find(|display| display.bounds.contains(page.bounds.center()))
        .ok_or("the page is on no display")?;
    // How much of the picture is black, and whether the page is.
    let looks = |sight: Sight| -> Result<(f64, bool), String> {
        set_sight(sight);
        let picture = platform.capture.capture(display).map_err(text)?;
        let is_black = |x, y| picture.pixel(x, y) == Some([0; 3]);
        let (width, height) = picture.size();
        let some = (0..height)
            .step_by(7)
            .flat_map(|y| (0..width).step_by(7).map(move |x| (x, y)));
        let (black, all) = some.fold((0_u32, 0_u32), |(black, all), (x, y)| {
            (black + u32::from(is_black(x, y)), all + 1)
        });
        // Beside the text, and not on a letter.
        let bounds = page.bounds;
        let place = Point::new(
            bounds.x + bounds.width * 0.9,
            bounds.y + bounds.height * 0.7,
        );
        let there = picture
            .map()
            .to_frame(place)
            .ok_or("the page is not in the picture")?;
        let share = f64::from(black) / f64::from(all);
        println!("  black: {:.0} percent", share * 100.0);
        Ok((share, is_black(there.x as u32, there.y as u32)))
    };
    let only = |app: &str| Sight {
        only: Some(app.to_owned()),
        ..Sight::default()
    };
    let hidden = Sight {
        hidden: vec![editor.app.clone()],
        ..Sight::default()
    };
    let (all, is_page_black) = looks(Sight::default())?;
    expect(!is_page_black, "the page is black without private mode")?;
    let (most, is_page_black) = looks(only(&editor.app))?;
    expect(!is_page_black, "the only app is black")?;
    expect(most > all + 0.1, "the rest can still be seen")?;
    // The taskbar and the Dock tell what else is open.
    expect(looks(hidden)?.1, "a hidden app can be seen")?;

    // Nothing of the others is read or listed either.
    set_sight(only(&editor.app));
    let listed = apps.windows().map_err(text)?;
    println!("  listed: {listed:?}");
    expect(
        !listed.is_empty() && listed.iter().all(|window| window.app == editor.app),
        "another app is listed",
    )?;
    to_front(other)?;
    let there = controls.read(Which::InFront).map_err(text)?;
    println!("  read in front: {:?} {:?}", there.app, there.title);
    expect(
        there.app == HIDDEN && there.title == HIDDEN && there.elements.is_empty(),
        "another app was read",
    )
}
