//! What a model may do, as tools it can call, and the check of every call.

use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sky_platform::{Key, parse_keys};
use sky_providers::{Tool, ToolCall};

const LONGEST_TEXT: usize = 5000;
const LONGEST_WAIT: f64 = 10.0;
const MOST_SCROLL_STEPS: u8 = 20;

/// Where on the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// A control from the list that came with the latest picture.
    Element(u32),
    /// A pixel of the latest picture of a display, counted from 1.
    Pixel { display: u32, x: f64, y: f64 },
    /// Where the pointer is right now. No model can ask for this: it is for
    /// the user, who says "click" and means what they are pointing at.
    Pointer,
    /// The control with these words on it. In a guide, for something that is
    /// not there before the user has done the step before.
    Named(String),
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

/// How something on the screen is pointed out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// A frame around a control.
    #[default]
    Highlight,
    Circle,
    Arrow,
    /// Only the words.
    Note,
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
    /// Only in a guide: the user types something into a control. Without a text
    /// it is something only they know.
    Fill {
        place: Option<Place>,
        text: Option<String>,
    },
    PressKeys {
        keys: Vec<Key>,
        /// As the model wrote them, for showing to the user.
        written: String,
    },
    OpenApp(String),
    FocusWindow(String),
    Wait(Duration),
    /// Draws something, says something about it, or both.
    Annotate {
        shape: Shape,
        text: Option<String>,
        place: Option<Place>,
    },
    AskUser {
        question: String,
        /// The answer is a password or a code, or the user has to do it
        /// themselves in the app.
        private: bool,
    },
    Done(String),
}

impl Action {
    /// Whether it is something that is done, and not only shown, asked or
    /// waited for.
    pub(crate) fn is_a_deed(&self) -> bool {
        !matches!(
            self,
            Self::Wait(_) | Self::Annotate { .. } | Self::AskUser { .. } | Self::Done(_)
        )
    }

    /// Whether it names a spot in a picture. That is only right for as long
    /// as the picture is.
    pub(crate) fn uses_pixels(&self) -> bool {
        let pixel = |place: &Place| matches!(place, Place::Pixel { .. });
        match self {
            Self::Drag { from, to } => pixel(from) || pixel(to),
            other => other.place().is_some_and(pixel),
        }
    }

    /// The one place it is about, if there is one.
    pub(crate) fn place(&self) -> Option<&Place> {
        match self {
            Self::Click { place, .. } => Some(place),
            Self::Scroll { place, .. }
            | Self::Annotate { place, .. }
            | Self::Fill { place, .. } => place.as_ref(),
            _ => None,
        }
    }

    /// Whether the safety gate judges it by what is on the screen. Turning
    /// the wheel where the pointer is, or opening an app, is judged by the
    /// step alone.
    pub(crate) fn is_judged_by_the_screen(&self) -> bool {
        match self {
            Self::Click { .. }
            | Self::Drag { .. }
            | Self::TypeText(_)
            | Self::Fill { .. }
            | Self::PressKeys { .. } => true,
            Self::Scroll { place, .. } | Self::Annotate { place, .. } => place.is_some(),
            Self::OpenApp(_)
            | Self::FocusWindow(_)
            | Self::Wait(_)
            | Self::AskUser { .. }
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

/// The tools offered to the model. In a guide the same ones show the user what
/// to do. Keep them in step with [`parse`].
#[must_use]
pub fn tools(guide: bool) -> Vec<Tool> {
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
    let text = |name: &str, description: &str| {
        (
            name.to_owned(),
            json!({ "type": "string", "description": description }),
        )
    };
    let owned = || {
        place
            .clone()
            .map(|(name, schema)| (name.to_owned(), schema))
    };
    // The place of a step. In a guide it can also be one that is still to come.
    let target = || {
        let label = text(
            "label",
            "Only for a control that an earlier step of this reply brings up, such as an item of a menu: the exact words on it.",
        );
        owned().into_iter().chain(guide.then_some(label))
    };
    let says = |acting: &'static str, guiding: &'static str| if guide { guiding } else { acting };
    let tool = |name, description, fields, required: &[&str]| {
        tool(name, description, fields, required, guide)
    };

    vec![
        tool(
            "click",
            says("Clicks once.", "Shows the person what to click, and waits until they have."),
            target().collect(),
            &[],
        ),
        tool(
            "double_click",
            says(
                "Clicks twice, for example to open a file.",
                "Shows the person what to double-click, for example to open a file.",
            ),
            target().collect(),
            &[],
        ),
        tool(
            "right_click",
            says("Opens the context menu.", "Shows the person where to open the context menu."),
            target().collect(),
            &[],
        ),
        tool(
            "drag",
            says("Drags from one place to another.", "Shows the person what to drag, and where to."),
            end("from").into_iter().chain(end("to")).collect(),
            &[],
        ),
        tool(
            "scroll",
            says(
                "Turns the mouse wheel. Give a place to scroll something other than what is under the pointer.",
                "Asks the person to scroll. Give a place to show where.",
            ),
            target()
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
        if guide {
            tool(
                "type_text",
                "Shows the person where to type, and what. It needs no click on the field before it.",
                target()
                    .chain([text(
                        "text",
                        "Exactly what to type. Leave it out for something only they know, such as their name, a password or a code, and say in purpose what belongs there.",
                    )])
                    .collect(),
                &[],
            )
        } else {
            tool(
                "type_text",
                "Types into the control that has the keyboard. Click it first. Never use this for passwords or codes.",
                vec![text("text", "Exactly what to type. A line break presses Enter.")],
                &["text"],
            )
        },
        tool(
            "press_keys",
            says("Presses keys together.", "Asks the person to press keys together."),
            vec![text("keys", "Joined with +, such as enter, ctrl+c, cmd+shift+t, alt+left, pagedown or f5.")],
            &["keys"],
        ),
        tool(
            "open_app",
            says(
                "Opens an installed app, or brings it to the front.",
                "Asks the person to open an app. Say in purpose how.",
            ),
            vec![text("name", "The app's name, such as Safari or Notepad.")],
            &["name"],
        ),
        tool(
            "focus_window",
            says("Brings an open window to the front.", "Asks the person to switch to an open window."),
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
            "Draws on the user's screen, to point something out or explain it. Changes nothing. Call it once for each thing: what one reply draws stays on the screen together. Without a place, the text is written at the bottom of the screen.",
            owned()
                .into_iter()
                .chain([
                    (
                        "shape".to_owned(),
                        json!({ "type": "string", "enum": ["highlight", "circle", "arrow", "note"], "description": "highlight frames a control, and is meant if this is left out. note is only the text." }),
                    ),
                    text("text", "A few words about it, in the user's language. Left out, it is only drawn."),
                ])
                .collect(),
            &[],
        ),
        tool(
            "ask_user",
            says(
                "Asks the user something you cannot find out yourself, or hands over a step only they may do, such as entering a password in the app. Never ask them to tell you a password or a code. Waits for the answer.",
                "Asks the person something you need to know to go on. Waits for the answer.",
            ),
            vec![
                text("question", "One short question, or what the user should do."),
                (
                    "private".to_owned(),
                    json!({ "type": "boolean", "description": "True if the answer would be a password, a PIN or a code, or if they have to do this themselves in the app. They then do it there, and you only hear whether they have. Otherwise false." }),
                ),
            ],
            &["question", "private"],
        ),
        tool(
            "done",
            says(
                "Ends the task, because it is finished or cannot be finished.",
                "Ends the guide, with the answer to a question or with what the person has reached.",
            ),
            vec![text(
                "summary",
                says(
                    "What was done, or why it was not possible, in one or two sentences.",
                    "The whole answer, or what they have reached, in one to three sentences and in their language.",
                ),
            )],
            &["summary"],
        ),
    ]
}

fn tool(
    name: &'static str,
    description: &'static str,
    fields: Vec<(String, Value)>,
    required: &[&str],
    guide: bool,
) -> Tool {
    let mut properties: serde_json::Map<_, _> = fields.into_iter().collect();
    let mut required = required.to_vec();
    if !["annotate", "ask_user", "done"].contains(&name) {
        let purpose = if guide {
            "What you say to the person about this step: what to do and why, in one or two short sentences, in the language they use."
        } else {
            "What this step is for, in a few words. The user sees it."
        };
        properties.insert(
            "purpose".to_owned(),
            json!({ "type": "string", "description": purpose }),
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
pub fn parse(call: &ToolCall, guide: bool) -> Result<Step, String> {
    // Nothing that acts can wait for a control to appear.
    let place = |element, x, y, display, label: Option<String>| -> Result<_, String> {
        let label = label.filter(|label| !label.trim().is_empty());
        if label.is_some() && !guide {
            return Err("there is no field called label".to_owned());
        }
        // Whoever knows the number knows more than the words.
        Ok(spot(element, x, y, display)?.or_else(|| label.map(Place::Named)))
    };
    let click = |kind| -> Result<_, String> {
        let fields: Pointing = read(call)?;
        let place = place(
            fields.element_id,
            fields.x,
            fields.y,
            fields.display,
            fields.label,
        )?;
        Ok((
            Action::Click {
                kind,
                place: place.ok_or_else(|| "give element_id, or x and y".to_owned())?,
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
            let from = spot(
                fields.from_element_id,
                fields.from_x,
                fields.from_y,
                fields.from_display,
            )?;
            let to = spot(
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
                    place: place(
                        fields.element_id,
                        fields.x,
                        fields.y,
                        fields.display,
                        fields.label,
                    )?,
                    direction: fields.direction,
                    steps: fields.steps,
                },
                fields.purpose,
            )
        }
        "type_text" => {
            let mut fields: Typing = read(call)?;
            // Weak models leave something out by leaving it empty.
            if guide {
                fields.text = fields.text.filter(|text| !text.trim().is_empty());
            }
            if fields
                .text
                .as_ref()
                .is_some_and(|text| text.is_empty() || text.chars().count() > LONGEST_TEXT)
            {
                return Err(format!("text must be 1 to {LONGEST_TEXT} characters"));
            }
            // Tabs would move to another control unnoticed, and other control
            // characters do nothing good.
            if fields
                .text
                .as_ref()
                .is_some_and(|text| text.chars().any(|c| c.is_control() && c != '\n'))
            {
                return Err("text may not contain control characters. Use press_keys".to_owned());
            }
            let place = place(
                fields.element_id,
                fields.x,
                fields.y,
                fields.display,
                fields.label,
            )?;
            let action = match (guide, place, fields.text) {
                (true, place, text) => Action::Fill { place, text },
                (false, None, Some(text)) => Action::TypeText(text),
                (false, Some(_), _) => {
                    return Err("type_text takes no place. Click the field first".to_owned());
                }
                (false, None, None) => return Err("text is missing".to_owned()),
            };
            (action, fields.purpose)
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
            let text = fields.text.filter(|text| !text.trim().is_empty());
            let place = spot(fields.element_id, fields.x, fields.y, fields.display)?;
            if text.is_none() && place.is_none() {
                return Err("give text, a place, or both".to_owned());
            }
            (
                Action::Annotate {
                    shape: fields.shape.unwrap_or_default(),
                    text,
                    place,
                },
                String::new(),
            )
        }
        "ask_user" => {
            let fields: Asking = read(call)?;
            (
                Action::AskUser {
                    question: filled("question", fields.question)?,
                    private: fields.private.unwrap_or_default(),
                },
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
fn spot(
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
    label: Option<String>,
    purpose: String,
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
    label: Option<String>,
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
    shape: Option<Shape>,
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Typing {
    element_id: Option<u32>,
    x: Option<f64>,
    y: Option<f64>,
    display: Option<u32>,
    label: Option<String>,
    text: Option<String>,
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
    private: Option<bool>,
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

    /// The fields of a call are exactly those that its tool offers.
    fn check(tool: &Tool, name: &str, mut arguments: Value, expected: &Action, guide: bool) {
        assert_eq!(tool.name, name);
        if tool.schema["properties"].get("purpose").is_some() {
            arguments["purpose"] = json!("because");
        }
        let step = parse(&call(name, arguments.clone()), guide).unwrap();
        assert_eq!(step.action, *expected);
        for field in arguments.as_object().unwrap().keys() {
            assert!(tool.schema["properties"].get(field).is_some(), "{field}");
        }
        for field in tool.schema["required"].as_array().unwrap() {
            assert!(arguments.get(field.as_str().unwrap()).is_some(), "{field}");
        }
        arguments["extra"] = json!(1);
        assert!(parse(&call(name, arguments), guide).is_err(), "{name}");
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
                    place: pixel.clone(),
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
                json!({ "text": "Here", "element_id": 7, "shape": "circle" }),
                Action::Annotate {
                    shape: Shape::Circle,
                    text: Some("Here".into()),
                    place: Some(Place::Element(7)),
                },
            ),
            (
                "ask_user",
                json!({ "question": "Which one?", "private": false }),
                Action::AskUser {
                    question: "Which one?".into(),
                    private: false,
                },
            ),
            (
                "done",
                json!({ "summary": "Sent." }),
                Action::Done("Sent.".into()),
            ),
        ];

        for guide in [false, true] {
            let tools = tools(guide);
            let names: Vec<_> = tools.iter().map(|tool| tool.name).collect();
            assert_eq!(names, examples.each_ref().map(|(name, ..)| *name));
            for (tool, (name, arguments, expected)) in tools.iter().zip(&examples) {
                // In a guide it is the user who types.
                let expected = match expected {
                    Action::TypeText(text) if guide => Action::Fill {
                        place: None,
                        text: Some(text.clone()),
                    },
                    expected => expected.clone(),
                };
                check(tool, name, arguments.clone(), &expected, guide);
            }
        }
    }

    #[test]
    fn a_guide_can_name_what_is_still_to_come() {
        let named = Place::Named("Save As...".into());
        let tools = tools(true);
        for (name, arguments, expected) in [
            (
                "click",
                json!({ "label": "Save As..." }),
                Action::Click {
                    kind: ClickKind::Single,
                    place: named.clone(),
                },
            ),
            (
                "scroll",
                json!({ "label": "Save As...", "direction": "up", "steps": 1 }),
                Action::Scroll {
                    place: Some(named.clone()),
                    direction: Direction::Up,
                    steps: 1,
                },
            ),
            // Only the user knows what belongs here.
            (
                "type_text",
                json!({ "element_id": 7 }),
                Action::Fill {
                    place: Some(Place::Element(7)),
                    text: None,
                },
            ),
            (
                "type_text",
                json!({ "label": "Save As...", "text": "Letter" }),
                Action::Fill {
                    place: Some(named.clone()),
                    text: Some("Letter".into()),
                },
            ),
            // The number says more than the words.
            (
                "click",
                json!({ "element_id": 7, "label": "Save As..." }),
                Action::Click {
                    kind: ClickKind::Single,
                    place: Place::Element(7),
                },
            ),
        ] {
            let tool = tools.iter().find(|tool| tool.name == name).unwrap();
            check(tool, name, arguments.clone(), &expected, true);
            // Whatever acts needs a control that is there already.
            let mut acting = arguments;
            acting["purpose"] = json!("because");
            assert!(parse(&call(name, acting), false).is_err(), "{name}");
        }
    }

    #[test]
    fn a_drawing_needs_a_place_or_words() {
        let draws = |arguments| parse(&call("annotate", arguments), false).map(|step| step.action);
        assert_eq!(
            draws(json!({ "element_id": 7, "text": null, "shape": null })),
            Ok(Action::Annotate {
                shape: Shape::Highlight,
                text: None,
                place: Some(Place::Element(7)),
            })
        );
        assert_eq!(
            draws(json!({ "text": "That was all." })),
            Ok(Action::Annotate {
                shape: Shape::Highlight,
                text: Some("That was all.".into()),
                place: None,
            })
        );
        for arguments in [
            json!({}),
            json!({ "text": " " }),
            json!({ "text": "x", "x": 5 }),
            json!({ "text": "x", "shape": "star" }),
        ] {
            assert!(draws(arguments.clone()).is_err(), "{arguments}");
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
            for guide in [false, true] {
                let result = parse(&call(name, arguments.clone()), guide);
                assert!(result.is_err(), "{name} {arguments}");
            }
        }
        // To a guide it says that the person knows what belongs there.
        let empty = call("type_text", json!({ "text": "", "purpose": "p" }));
        assert!(parse(&empty, false).is_err());
        let fills = Action::Fill {
            place: None,
            text: None,
        };
        assert_eq!(parse(&empty, true).unwrap().action, fills);
    }
}
