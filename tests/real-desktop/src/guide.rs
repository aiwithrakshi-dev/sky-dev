//! What a guide asks the system while it waits for the user. No pretend
//! computer can tell whether the real one answers like this.

use std::{thread, time::Duration};

use sky_platform::{Key, OpenWindow, Platform, PlatformError, Which};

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
