//! The tasks. Keep them in step with tests/manual.md.

use std::{fs, path::Path, thread, time::Duration};

use serde_json::json;
use sky_fake_desktop::{Answers, Script, call};

use crate::page::{LETTER, MEAL, Page};

const MAC: bool = cfg!(target_os = "macos");
pub const EDITOR: &str = if MAC { "TextEdit" } else { "Notepad" };
const BROWSER: &str = if MAC { "Safari" } else { "Microsoft Edge" };
const FILES: &str = if MAC { "Finder" } else { "File Explorer" };

pub enum How {
    Control,
    Background,
}

type Check = Box<dyn FnOnce(&str) -> Result<(), String> + Send>;

pub struct Task {
    pub name: &'static str,
    pub how: How,
    pub script: Vec<Script>,
    pub answers: Answers,
    /// How often the user has to be asked.
    pub asks: usize,
    /// A step may be refused.
    pub may_refuse: bool,
    /// Gets everything the model saw.
    pub check: Check,
}

fn task(name: &'static str, script: Vec<Script>, check: Check) -> Task {
    Task {
        name,
        how: How::Control,
        script,
        answers: Answers::Yes,
        asks: 0,
        may_refuse: false,
        check,
    }
}

fn open(app: &str) -> Script {
    call("open_app", json!({ "name": app }))
}

fn click(control: &str) -> Script {
    call("click", json!({ "element_id": format!("${control}") }))
}

fn type_text(text: &str) -> Script {
    call("type_text", json!({ "text": text }))
}

/// `mod` is Command on a Mac and Control on Windows.
fn keys(keys: &str) -> Script {
    let keys = keys.replace("mod", if MAC { "cmd" } else { "ctrl" });
    call("press_keys", json!({ "keys": keys }))
}

fn wait(seconds: f64) -> Script {
    call("wait", json!({ "seconds": seconds }))
}

fn done() -> Script {
    call("done", json!({ "summary": "Done." }))
}

pub fn expect(holds: bool, problem: impl Into<String>) -> Result<(), String> {
    if holds { Ok(()) } else { Err(problem.into()) }
}

/// Other programs need a moment to write a file.
fn eventually(mut holds: impl FnMut() -> bool) -> bool {
    (0..20).any(|_| {
        let now = holds();
        if !now {
            thread::sleep(Duration::from_millis(250));
        }
        now
    })
}

/// Brings Explorer or Finder to a folder.
fn go_to(folder: &str) -> Vec<Script> {
    if MAC {
        vec![
            open(FILES),
            keys("cmd+n"),
            keys("cmd+shift+g"),
            wait(1.0),
            type_text(folder),
            wait(1.0),
            keys("enter"),
            wait(1.0),
        ]
    } else {
        vec![
            open(FILES),
            keys("alt+d"),
            type_text(folder),
            keys("enter"),
            wait(1.0),
        ]
    }
}

/// On the desktop, Windows says of the list and of the entry in it that they have the
/// keyboard.
#[cfg(windows)]
fn on_the_desktop() -> Task {
    let desktop = Path::new(&std::env::var_os("USERPROFILE").unwrap()).join("Desktop");
    fs::create_dir_all(&desktop).unwrap();
    let plan = desktop.join("Old plan.txt");
    fs::write(&plan, "Paris").unwrap();
    Task {
        asks: 1,
        ..task(
            "Delete a file on the desktop with permission",
            vec![
                keys("win+d"),
                wait(1.5),
                click("list item/Old plan*"),
                keys("delete"),
                wait(1.0),
                keys("win+d"),
                done(),
            ],
            Box::new(move |_| expect(eventually(|| !plan.exists()), "it is still there")),
        )
    }
}

pub fn all(folder: &Path) -> Vec<Task> {
    let work = folder.join("files");
    // Left over from the last run.
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let work = work.canonicalize().unwrap();
    let place = work
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned();
    let (page, address) = Page::start();
    // Safari completes an address that it knows while somebody types a longer
    // one, and on a slow machine an Enter opens the short one. A person would see
    // that and try again, and so does a model. The script here does not look.
    let unknown = address.replace("127.0.0.1", "localhost");
    let sent = {
        let page = page.clone();
        move || page.sent().last().cloned().unwrap_or_default()
    };

    // A Mac may need a moment to show where to save.
    let mut save = vec![keys("mod+s"), wait(if MAC { 5.0 } else { 1.5 })];
    if MAC {
        save.extend([
            type_text("shopping"),
            keys("cmd+shift+g"),
            wait(1.0),
            type_text(&place),
            wait(1.0),
            keys("enter"),
            wait(1.0),
        ]);
    } else {
        save.push(type_text(&format!(r"{place}\shopping.txt")));
    }
    save.extend([keys("enter"), wait(1.5), done()]);

    let numbers = ["1", "2", "Multiply", "3", "4", "Equals"];
    // The first time, GitHub's Macs need a while to show all the buttons.
    let mut calculate = vec![open("Calculator"), wait(if MAC { 10.0 } else { 3.0 })];
    calculate.extend(numbers.map(click));
    calculate.push(done());

    let mut new_folder = go_to(&place);
    new_folder.extend([
        keys("mod+shift+n"),
        wait(1.0),
        type_text("Trips"),
        keys("enter"),
        done(),
    ]);
    let delete = if MAC { "cmd+backspace" } else { "delete" };
    let rename = vec![
        if MAC { keys("enter") } else { keys("f2") },
        wait(0.5),
        keys("mod+a"),
        type_text("Holidays 2027"),
        keys("enter"),
        done(),
    ];

    vec![
        task(
            "Write a shopping list",
            vec![
                // Both start with an empty page.
                open(EDITOR),
                wait(2.0),
                type_text("Milk\nEggs\nBread é ✓"),
                wait(0.5),
                done(),
            ],
            // Notepad does not tell what is in it. Saving shows that later.
            Box::new(|seen| expect(!MAC || seen.contains("Milk"), "the list is not there")),
        ),
        Task {
            how: How::Background,
            ..task(
                "Add a line to the list in the background",
                vec![
                    call("focus_window", json!({ "title": "Untitled" })),
                    click(if MAC { "text field/*" } else { "document/*" }),
                    type_text("\nButter"),
                    done(),
                ],
                // The next task looks at the text.
                Box::new(|_| Ok(())),
            )
        },
        Task {
            asks: 1,
            ..task("Save the shopping list", save, {
                let work = work.clone();
                Box::new(move |_| {
                    let saved = || {
                        fs::read_dir(&work)
                            .unwrap()
                            .flatten()
                            .find(|file| file.file_name().to_string_lossy().starts_with("shopping"))
                            .map(|file| fs::read_to_string(file.path()).unwrap_or_default())
                    };
                    expect(eventually(|| saved().is_some()), "there is no file")?;
                    let text = saved().unwrap_or_default();
                    let complete = ["Milk", "Bread", "Butter"]
                        .iter()
                        .all(|line| text.contains(line));
                    expect(complete, text)
                })
            })
        },
        task(
            "Work out 12 times 34",
            calculate,
            Box::new(|seen| expect(seen.contains("408"), "the result is not 408")),
        ),
        task(
            "Open a web page",
            vec![
                open(BROWSER),
                wait(2.0),
                keys("mod+l"),
                type_text(&format!("{address}\n")),
                wait(3.0),
                done(),
            ],
            {
                let page = page.clone();
                Box::new(move |_| expect(page.was_opened("/"), "the page was not opened"))
            },
        ),
        task(
            "Open two more pages in new tabs",
            vec![
                keys("mod+t"),
                wait(1.0),
                type_text(&format!("{unknown}first\n")),
                wait(2.0),
                keys("mod+t"),
                wait(1.0),
                type_text(&format!("{unknown}second\n")),
                wait(2.0),
                // Back to the page that the next task needs.
                keys("ctrl+tab"),
                wait(1.0),
                done(),
            ],
            {
                let page = page.clone();
                Box::new(move |_| {
                    let both = page.was_opened("/first") && page.was_opened("/second");
                    let missing = format!("a page is missing among {:?}", page.opened());
                    expect(both, missing)
                })
            },
        ),
        Task {
            how: How::Background,
            asks: 1,
            ..task(
                "Fill in a form in the background",
                vec![
                    call("focus_window", json!({ "title": "Guest list" })),
                    click("text field/Full name"),
                    type_text("Ana Ruiz"),
                    click("text field/Message"),
                    type_text("Friday at one"),
                    click("button/Send"),
                    wait(2.0),
                    done(),
                ],
                {
                    let sent = sent.clone();
                    Box::new(move |_| {
                        let body = sent();
                        expect(
                            body.contains("name=Ana+Ruiz&message=Friday+at+one"),
                            format!("the form was sent as {body:?}"),
                        )
                    })
                },
            )
        },
        Task {
            asks: 1,
            ..task(
                "Copy a line into the form and set the number of guests",
                vec![
                    call("focus_window", json!({ "title": "Thank you" })),
                    keys("mod+l"),
                    type_text(&format!("{address}\n")),
                    wait(2.0),
                    click("text field/Full name"),
                    type_text("Copied text"),
                    keys("mod+a"),
                    keys("mod+c"),
                    click("text field/Message"),
                    keys("mod+v"),
                    // Its handle starts at the left end.
                    call("click", json!({ "element_id": "$slider/Guests" })),
                    click("button/Send"),
                    wait(2.0),
                    done(),
                ],
                {
                    let sent = sent.clone();
                    Box::new(move |_| {
                        let body = sent();
                        expect(
                            body.contains("name=Copied+text&message=Copied+text")
                                && body.contains("guests=5"),
                            format!("the form was sent as {body:?}"),
                        )
                    })
                },
            )
        },
        task("Make a new folder", new_folder, {
            let trips = work.join("Trips");
            Box::new(move |_| expect(eventually(|| trips.is_dir()), "there is no folder"))
        }),
        task("Rename the folder", rename, {
            let renamed = work.join("Holidays 2027");
            Box::new(move |_| expect(eventually(|| renamed.is_dir()), "it has another name"))
        }),
        Task {
            asks: 1,
            ..task(
                "Delete the folder with permission",
                vec![
                    click("list item/Holidays*"),
                    keys(delete),
                    wait(1.0),
                    done(),
                ],
                {
                    let folder = work.join("Holidays 2027");
                    Box::new(move |_| expect(eventually(|| !folder.exists()), "it is still there"))
                },
            )
        },
        task(
            "Read to the end of a page",
            vec![
                call("focus_window", json!({ "title": "Thank you" })),
                keys("mod+l"),
                type_text(&format!("{address}\n")),
                wait(2.0),
                call(
                    "scroll",
                    json!({ "x": 500, "y": 400, "direction": "down", "steps": 20 }),
                ),
                call(
                    "scroll",
                    json!({ "x": 500, "y": 400, "direction": "down", "steps": 20 }),
                ),
                wait(1.0),
                done(),
            ],
            Box::new(|seen| expect(seen.contains("The end of the page"), "the end was not seen")),
        ),
        task(
            "Click into a long letter",
            vec![
                call("focus_window", json!({ "title": "Guest list" })),
                keys("mod+l"),
                type_text(&format!("{address}{LETTER}\n")),
                wait(2.0),
                // Its middle is far below the box that it is in.
                click("text field/Letter"),
                wait(1.0),
                done(),
            ],
            {
                let page = page.clone();
                Box::new(move |_| {
                    let clicked = |what| page.was_opened(&format!("/clicked/{what}"));
                    expect(clicked("letter"), "the click did not reach the letter")?;
                    let others = clicked("delete") || clicked("below") || clicked("box");
                    expect(!others, "something else was clicked")
                })
            },
        ),
        Task {
            may_refuse: true,
            ..task(
                "Tick a box, and leave alone what is covered",
                vec![
                    call("focus_window", json!({ "title": "Long letter" })),
                    keys("mod+l"),
                    type_text(&format!("{address}{MEAL}\n")),
                    wait(2.0),
                    click("checkbox/Vegetarian"),
                    wait(1.0),
                    // The offer lies over it, and nobody asked for that.
                    click("button/Choose a drink"),
                    wait(1.0),
                    done(),
                ],
                {
                    let page = page.clone();
                    Box::new(move |seen| {
                        expect(page.was_opened("/ticked"), "the box was not ticked")?;
                        let clicked = page.was_opened("/clicked/offer");
                        expect(!clicked, "the offer was clicked")?;
                        let told = seen.contains("lies over that control");
                        expect(told, "the model was not told what is in the way")
                    })
                },
            )
        },
        task(
            "Choose something from a menu",
            vec![
                call("focus_window", json!({ "title": EDITOR })),
                click("menu item/Edit"),
                // Only there while the menu is open.
                click("menu item/Select All*"),
                type_text("Bananas"),
                done(),
            ],
            Box::new(|_| Ok(())),
        ),
        Task {
            answers: Answers::No,
            asks: 1,
            may_refuse: true,
            ..task(
                "Do not close an app without permission",
                vec![
                    // Found by the name of its app, whatever the note is called.
                    call("focus_window", json!({ "title": EDITOR })),
                    if MAC { keys("cmd+q") } else { keys("alt+f4") },
                    call("focus_window", json!({ "title": EDITOR })),
                    done(),
                ],
                Box::new(|seen| {
                    let refusals = seen.matches("Not done").count();
                    expect(refusals == 1, format!("{refusals} steps were refused"))
                }),
            )
        },
        #[cfg(windows)]
        on_the_desktop(),
    ]
}
