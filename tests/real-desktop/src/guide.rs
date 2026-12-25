//! What a guide asks the system while it waits for the user. No pretend
//! computer can tell whether the real one answers like this.

use std::{thread, time::Duration};

use sky_platform::{OpenWindow, Platform, PlatformError, Which};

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
    let seen = controls.read(Which::BehindOurs, 5000).map_err(text)?;
    let page = seen
        .elements
        .iter()
        .find(|element| ["document", "text field"].contains(&element.role))
        .ok_or("the editor has no page")?;
    println!("  marked: [{}] {} {:?}", page.id, page.role, page.bounds);
    expect(
        controls.in_sight(page.id).map_err(text)?,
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
    let elsewhere = controls.read(Which::BehindOurs, 5000).map_err(text)?;
    expect(
        elsewhere.elements.iter().all(|other| other.id != page.id),
        "two controls have the same number",
    )?;
    println!(
        "  behind {:?}, it is in sight: {:?}",
        other.title,
        controls.in_sight(page.id)
    );
    let meanwhile = controls.check(page.id).map_err(text)?;
    expect(meanwhile.role == page.role, "the page has changed")?;
    to_front(editor)?;
    expect(
        controls.in_sight(page.id).map_err(text)?,
        "the page is not found again",
    )?;
    controls.keep(&[]).map_err(text)
}
