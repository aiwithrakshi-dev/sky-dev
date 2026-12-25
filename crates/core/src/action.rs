//! What a model may do, as tools it can call, and the check of every call.

use std::time::Duration;

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sky_platform::{Key, parse_keys};
use sky_providers::{Tool, ToolCall};

const LONGEST_TEXT: usize = 5000;
const LONGEST_WAIT: f64 = 10.0;
const MOST_SCROLL_STEPS: u8 = 20;

/// Where on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// A control from the list that came with the latest picture.
    Element(u32),
    /// A pixel of the latest picture of a display, counted from 1.
    Pixel { display: u32, x: f64, y: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickKind {
    Single,
    Double,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Click {
        kind: ClickKind,
        place: Place,
    },
    Drag {
        from: Place,
        to: Place,
    },
    Scroll {
        /// The pointer's own position if `None`.
        place: Option<Place>,
        direction: Direction,
        steps: u8,
    },
    TypeText(String),
    PressKeys {
        keys: Vec<Key>,
        /// As the model wrote them, for showing to the user.
        written: String,
    },
    OpenApp(String),
    FocusWindow(String),
    Wait(Duration),
    Annotate {
        text: String,
        place: Option<Place>,
    },
    AskUser(String),
    Done(String),
}

impl Action {
    /// Whether it names a spot in a picture. That is only right for as long
    /// as the picture is.
    pub(crate) fn uses_pixels(&self) -> bool {
        let pixel = |place: &Place| matches!(place, Place::Pixel { .. });
        match self {
            Self::Click { place, .. } => pixel(place),
            Self::Drag { from, to } => pixel(from) || pixel(to),
            Self::Scroll { place, .. } | Self::Annotate { place, .. } => {
                place.as_ref().is_some_and(pixel)
            }
            _ => false,
        }
    }

    /// Whether the safety gate judges it by what is on the screen. Turning
    /// the wheel where the pointer is, or opening an app, is judged by the
    /// step alone.
    pub(crate) fn is_judged_by_the_screen(&self) -> bool {
        match self {
            Self::Click { .. } | Self::Drag { .. } | Self::TypeText(_) | Self::PressKeys { .. } => {
                true
            }
            Self::Scroll { place, .. } | Self::Annotate { place, .. } => place.is_some(),
            Self::OpenApp(_)
            | Self::FocusWindow(_)
            | Self::Wait(_)
            | Self::AskUser(_)
            | Self::Done(_) => false,
        }
    }
}

/// One action, and what the model says it is for.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub action: Action,
    pub purpose: String,
}

/// The tools offered to the model. Keep them in step with [`parse`].
#[must_use]
pub fn tools() -> Vec<Tool> {
    let place = [
        (
            "element_id",
            json!({ "type": "integer", "description": "The number of a control in the latest list. Preferred." }),
        ),
        (
            "x",
            json!({ "type": "number", "description": "Pixel in the latest picture, if the control is not in the list." }),
        ),
        ("y", json!({ "type": "number" })),
        (
            "display",
            json!({ "type": "integer", "description": "The display that x and y belong to. 1 if left out." }),
        ),
    ];
    let end = |prefix: &str| {
        place
            .clone()
            .map(|(name, schema)| (format!("{prefix}_{name}"), schema))
    };
    let owned = || {
        place
            .clone()
            .map(|(name, schema)| (name.to_owned(), schema))
    };
    let text = |name: &str, description: &str| {
        (
            name.to_owned(),
            json!({ "type": "string", "description": description }),
        )
    };

    vec![
        tool("click", "Clicks once.", owned().to_vec(), &[]),
        tool("double_click", "Clicks twice, for example to open a file.", owned().to_vec(), &[]),
        tool("right_click", "Opens the context menu.", owned().to_vec(), &[]),
        tool(
            "drag",
            "Drags from one place to another.",
            end("from").into_iter().chain(end("to")).collect(),
            &[],
        ),
        tool(
            "scroll",
            "Turns the mouse wheel. Give a place to scroll something other than what is under the pointer.",
            owned()
                .into_iter()
                .chain([
                    (
                        "direction".to_owned(),
                        json!({ "type": "string", "enum": ["up", "down", "left", "right"] }),
                    ),
                    (
                        "steps".to_owned(),
                        json!({ "type": "integer", "description": "Wheel steps, 1 to 20. A page is about 5." }),
                    ),
                ])
                .collect(),
            &["direction", "steps"],
        ),
        tool(
            "type_text",
            "Types into the control that has the keyboard. Click it first. Never use this for passwords or codes.",
            vec![text("text", "Exactly what to type. A line break presses Enter.")],
            &["text"],
        ),
        tool(
            "press_keys",
            "Presses keys together.",
            vec![text("keys", "Joined with +, such as enter, ctrl+c, cmd+shift+t, alt+left, pagedown or f5.")],
            &["keys"],
        ),
        tool(
            "open_app",
            "Opens an installed app, or brings it to the front.",
            vec![text("name", "The app's name, such as Safari or Notepad.")],
            &["name"],
        ),
        tool(
            "focus_window",
            "Brings an open window to the front.",
            vec![text("title", "The window's title, or part of it.")],
            &["title"],
        ),
        tool(
            "wait",
            "Waits for the screen to change, for example while a page loads.",
            vec![(
                "seconds".to_owned(),
                json!({ "type": "number", "description": "0.1 to 10" }),
            )],
            &["seconds"],
        ),
        tool(
            "annotate",
            "Shows a short note on the user's screen.",
            owned().into_iter().chain([text("text", "The note.")]).collect(),
            &["text"],
        ),
        tool(
            "ask_user",
            "Asks the user something you cannot find out yourself, or hands over a step only they may do, such as entering a password. Waits for the answer.",
            vec![text("question", "One short question, or what the user should do.")],
            &["question"],
        ),
        tool(
            "done",
            "Ends the task, because it is finished or cannot be finished.",
            vec![text("summary", "What was done, or why it was not possible, in one or two sentences.")],
            &["summary"],
        ),
    ]
}

fn tool(
    name: &'static str,
    description: &'static str,
    fields: Vec<(String, Value)>,
    required: &[&str],
) -> Tool {
    let mut properties: serde_json::Map<_, _> = fields.into_iter().collect();
    let mut required = required.to_vec();
    if !["done", "ask_user"].contains(&name) {
        properties.insert(
            "purpose".to_owned(),
            json!({ "type": "string", "description": "What this step is for, in a few words. The user sees it." }),
        );
        required.push("purpose");
    }
    Tool {
        name,
        description,
        schema: json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        }),
    }
}

/// Checks a call from a model. The error is written for the model, so that it
/// can correct itself.
pub fn parse(call: &ToolCall) -> Result<Step, String> {
    let click = |kind| -> Result<_, String> {
        let fields: Pointing = read(call)?;
        Ok((
            Action::Click {
                kind,
                place: fields.place()?,
            },
            fields.purpose,
        ))
    };
    let (action, purpose) = match call.name.as_str() {
        "click" => click(ClickKind::Single)?,
        "double_click" => click(ClickKind::Double)?,
        "right_click" => click(ClickKind::Right)?,
        "drag" => {
            let fields: Dragging = read(call)?;
            let from = place(
                fields.from_element_id,
                fields.from_x,
                fields.from_y,
                fields.from_display,
            )?;
            let to = place(
                fields.to_element_id,
                fields.to_x,
                fields.to_y,
                fields.to_display,
            )?;
            let missing = || "drag needs both a start and an end".to_owned();
            (
                Action::Drag {
                    from: from.ok_or_else(missing)?,
                    to: to.ok_or_else(missing)?,
                },
                fields.purpose,
            )
        }
        "scroll" => {
            let fields: Scrolling = read(call)?;
            if !(1..=MOST_SCROLL_STEPS).contains(&fields.steps) {
                return Err(format!("steps must be 1 to {MOST_SCROLL_STEPS}"));
            }
            (
                Action::Scroll {
                    place: place(fields.element_id, fields.x, fields.y, fields.display)?,
                    direction: fields.direction,
                    steps: fields.steps,
                },
                fields.purpose,
            )
        }
        "type_text" => {
            let fields: Typing = read(call)?;
            if fields.text.is_empty() || fields.text.chars().count() > LONGEST_TEXT {
                return Err(format!("text must be 1 to {LONGEST_TEXT} characters"));
            }
            // Tabs would move to another control unnoticed, and other control
            // characters do nothing good.
            if fields.text.chars().any(|c| c.is_control() && c != '\n') {
                return Err("text may not contain control characters. Use press_keys".to_owned());
            }
            (Action::TypeText(fields.text), fields.purpose)
        }
        "press_keys" => {
            let fields: Pressing = read(call)?;
            let keys = parse_keys(&fields.keys).map_err(|error| error.to_string())?;
            (
                Action::PressKeys {
                    keys,
                    written: fields.keys,
                },
                fields.purpose,
            )
        }
        "open_app" => {
            let fields: Opening = read(call)?;
            (
                Action::OpenApp(filled("name", fields.name)?),
                fields.purpose,
            )
        }
        "focus_window" => {
            let fields: Focusing = read(call)?;
            (
                Action::FocusWindow(filled("title", fields.title)?),
                fields.purpose,
            )
        }
        "wait" => {
            let fields: Waiting = read(call)?;
            if !(0.1..=LONGEST_WAIT).contains(&fields.seconds) {
                return Err(format!("seconds must be 0.1 to {LONGEST_WAIT}"));
            }
            (
                Action::Wait(Duration::from_secs_f64(fields.seconds)),
                fields.purpose,
            )
        }
        "annotate" => {
            let fields: Annotating = read(call)?;
            (
                Action::Annotate {
                    text: filled("text", fields.text)?,
                    place: place(fields.element_id, fields.x, fields.y, fields.display)?,
                },
                fields.purpose,
            )
        }
        "ask_user" => {
            let fields: Asking = read(call)?;
            (
                Action::AskUser(filled("question", fields.question)?),
                String::new(),
            )
        }
        "done" => {
            let fields: Finishing = read(call)?;
            (
                Action::Done(filled("summary", fields.summary)?),
                String::new(),
            )
        }
        other => return Err(format!("there is no tool called {other}")),
    };
    Ok(Step { action, purpose })
}

fn read<T: DeserializeOwned>(call: &ToolCall) -> Result<T, String> {
    serde_json::from_value(call.arguments.clone()).map_err(|error| error.to_string())
}

fn filled(name: &str, text: String) -> Result<String, String> {
    if text.trim().is_empty() {
        Err(format!("{name} is empty"))
    } else {
        Ok(text)
    }
}

/// `None` if no place was given at all.
fn place(
    element: Option<u32>,
    x: Option<f64>,
    y: Option<f64>,
    display: Option<u32>,
) -> Result<Option<Place>, String> {
    match (element, x, y) {
        // Some models fill in the pixel as well. The control is more precise.
        (Some(element), ..) => Ok(Some(Place::Element(element))),
        (None, Some(x), Some(y)) => Ok(Some(Place::Pixel {
            display: display.unwrap_or(1),
            x,
            y,
        })),
        (None, None, None) => Ok(None),
        _ => Err("give both x and y".to_owned()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pointing {
    element_id: Option<u32>,
    x: Option<f64>,
    y: Option<f64>,
    display: Option<u32>,
    purpose: String,
}

impl Pointing {
    fn place(&self) -> Result<Place, String> {
        place(self.element_id, self.x, self.y, self.display)?
            .ok_or_else(|| "give element_id, or x and y".to_owned())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dragging {
    from_element_id: Option<u32>,
    from_x: Option<f64>,
    from_y: Option<f64>,
    from_display: Option<u32>,
    to_element_id: Option<u32>,
    to_x: Option<f64>,
    to_y: Option<f64>,
    to_display: Option<u32>,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scrolling {
    element_id: Option<u32>,
    x: Option<f64>,
    y: Option<f64>,
    display: Option<u32>,
    direction: Direction,
    steps: u8,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Annotating {
    element_id: Option<u32>,
    x: Option<f64>,
    y: Option<f64>,
    display: Option<u32>,
    text: String,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Typing {
    text: String,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pressing {
    keys: String,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Opening {
    name: String,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Focusing {
    title: String,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Waiting {
    seconds: f64,
    purpose: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asking {
    question: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finishing {
    summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, arguments: Value) -> ToolCall {
        ToolCall {
            id: "1".into(),
            name: name.into(),
            arguments,
        }
    }

    #[test]
    fn every_tool_is_understood() {
        let pixel = Place::Pixel {
            display: 2,
            x: 10.0,
            y: 20.5,
        };
        let examples = [
            (
                "click",
                json!({ "element_id": 7 }),
                Action::Click {
                    kind: ClickKind::Single,
                    place: Place::Element(7),
                },
            ),
            (
                "double_click",
                json!({ "x": 10, "y": 20.5, "display": 2 }),
                Action::Click {
                    kind: ClickKind::Double,
                    place: pixel,
                },
            ),
            (
                "right_click",
                json!({ "element_id": 7, "x": null, "y": null, "display": null }),
                Action::Click {
                    kind: ClickKind::Right,
                    place: Place::Element(7),
                },
            ),
            (
                "drag",
                json!({ "from_element_id": 7, "to_x": 10, "to_y": 20.5, "to_display": 2 }),
                Action::Drag {
                    from: Place::Element(7),
                    to: pixel,
                },
            ),
            (
                "scroll",
                json!({ "direction": "down", "steps": 3 }),
                Action::Scroll {
                    place: None,
                    direction: Direction::Down,
                    steps: 3,
                },
            ),
            (
                "type_text",
                json!({ "text": "Hi\nthere" }),
                Action::TypeText("Hi\nthere".into()),
            ),
            (
                "press_keys",
                json!({ "keys": "ctrl+s" }),
                Action::PressKeys {
                    keys: vec![Key::Control, Key::Char('s')],
                    written: "ctrl+s".into(),
                },
            ),
            (
                "open_app",
                json!({ "name": "Notepad" }),
                Action::OpenApp("Notepad".into()),
            ),
            (
                "focus_window",
                json!({ "title": "Inbox" }),
                Action::FocusWindow("Inbox".into()),
            ),
            (
                "wait",
                json!({ "seconds": 1.5 }),
                Action::Wait(Duration::from_millis(1500)),
            ),
            (
                "annotate",
                json!({ "text": "Here", "element_id": 7 }),
                Action::Annotate {
                    text: "Here".into(),
                    place: Some(Place::Element(7)),
                },
            ),
            (
                "ask_user",
                json!({ "question": "Which one?" }),
                Action::AskUser("Which one?".into()),
            ),
            (
                "done",
                json!({ "summary": "Sent." }),
                Action::Done("Sent.".into()),
            ),
        ];

        let tools = tools();
        let names: Vec<_> = tools.iter().map(|tool| tool.name).collect();
        assert_eq!(names, examples.each_ref().map(|(name, ..)| *name));
        for (tool, (name, mut arguments, expected)) in tools.iter().zip(examples) {
            let takes_purpose = tool.schema["properties"].get("purpose").is_some();
            if takes_purpose {
                arguments["purpose"] = json!("because");
            }
            let step = parse(&call(name, arguments.clone())).unwrap();
            assert_eq!(step.action, expected);

            // The schema and the check agree on which fields exist.
            for field in arguments.as_object().unwrap().keys() {
                assert!(tool.schema["properties"].get(field).is_some(), "{field}");
            }
            arguments["extra"] = json!(1);
            assert!(parse(&call(name, arguments)).is_err(), "{name}");
        }
    }

    #[test]
    fn mistakes_are_refused() {
        for (name, arguments) in [
            ("click", json!({ "purpose": "p" })),
            ("click", json!({ "x": 5, "purpose": "p" })),
            ("click", json!({ "element_id": 7 })),
            ("click", json!({ "element_id": -1, "purpose": "p" })),
            ("click", json!({ "element_id": "7", "purpose": "p" })),
            ("drag", json!({ "from_element_id": 7, "purpose": "p" })),
            (
                "scroll",
                json!({ "direction": "down", "steps": 0, "purpose": "p" }),
            ),
            (
                "scroll",
                json!({ "direction": "down", "steps": 21, "purpose": "p" }),
            ),
            (
                "scroll",
                json!({ "direction": "in", "steps": 1, "purpose": "p" }),
            ),
            ("type_text", json!({ "text": "", "purpose": "p" })),
            ("type_text", json!({ "text": "a\tb", "purpose": "p" })),
            (
                "type_text",
                json!({ "text": "x".repeat(5001), "purpose": "p" }),
            ),
            (
                "press_keys",
                json!({ "keys": "ctrl+nothing", "purpose": "p" }),
            ),
            ("open_app", json!({ "name": " ", "purpose": "p" })),
            ("wait", json!({ "seconds": 11, "purpose": "p" })),
            ("wait", json!({ "seconds": -1, "purpose": "p" })),
            ("done", json!({})),
            ("run_shell", json!({ "command": "rm -rf /" })),
            ("click", json!("not an object")),
        ] {
            let result = parse(&call(name, arguments.clone()));
            assert!(result.is_err(), "{name} {arguments}");
        }
    }
}
