use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use serde_json::{Value, json};
use sky_providers::{
    CancellationToken, Decider, Decision, Input, Planner, ProviderError, ProviderId, Question,
    Reply, Request, Result, Stop, ToolCall, Turn, Usage,
};

/// What a scripted model does when it is asked.
pub enum Script {
    /// Calls these tools. A `"$Name"` argument becomes the number of the
    /// control called Name in the latest list. `"$button/Name"` also asks for
    /// its role, `"$Na*"` takes the first name that begins like this, and
    /// `"$button/*"` the first with that role.
    Call(Vec<(&'static str, Value)>),
    Say(String),
    /// Says something, and calls a tool in the same reply.
    SayAndCall(String, &'static str),
    Fail(ProviderError),
    /// Never answers.
    Hang,
    /// Something happens while the model takes its time, and then it answers.
    Meanwhile(Box<dyn FnOnce() + Send>, Box<Script>),
}

/// One tool call. Adds a purpose where one is needed.
pub fn call(name: &'static str, arguments: Value) -> Script {
    together(vec![(name, arguments)])
}

/// Several calls in one reply.
pub fn together(calls: Vec<(&'static str, Value)>) -> Script {
    let calls = calls.into_iter().map(|(name, mut arguments)| {
        let needs_purpose = !["done", "ask_user", "annotate"].contains(&name);
        if needs_purpose && arguments.get("purpose").is_none() {
            arguments["purpose"] = json!(format!("Test of {name}"));
        }
        (name, arguments)
    });
    Script::Call(calls.collect())
}

pub fn says(text: &str) -> Script {
    Script::Say(text.to_owned())
}

pub fn says_and_calls(text: &str, tool: &'static str) -> Script {
    Script::SayAndCall(text.to_owned(), tool)
}

pub fn fails(error: ProviderError) -> Script {
    Script::Fail(error)
}

pub fn hangs() -> Script {
    Script::Hang
}

pub fn meanwhile(action: impl FnOnce() + Send + 'static, then: Script) -> Script {
    Script::Meanwhile(Box::new(action), Box::new(then))
}

/// How long a model takes while something happens.
const PLANNING: Duration = Duration::from_secs(5);

/// Follows a script, whatever is on the screen.
pub struct ScriptedPlanner {
    script: Mutex<VecDeque<Script>>,
    requests: Mutex<Vec<Request>>,
}

impl ScriptedPlanner {
    pub fn new(script: impl IntoIterator<Item = Script>) -> Self {
        Self {
            script: Mutex::new(script.into_iter().collect()),
            requests: Mutex::default(),
        }
    }

    /// Everything it was asked.
    pub fn requests(&self) -> MutexGuard<'_, Vec<Request>> {
        self.requests.lock().unwrap()
    }

    /// The text and the number of pictures that a request added.
    pub fn news(&self, request: usize) -> (String, usize) {
        let requests = self.requests();
        contents(requests[request].turns.last().unwrap())
    }
}

fn contents(turn: &Turn) -> (String, usize) {
    let inputs: Vec<&Input> = match turn {
        Turn::User(content) => content.iter().collect(),
        Turn::ToolResults(results) => results.iter().flat_map(|result| &result.content).collect(),
        Turn::Model(_) => Vec::new(),
    };
    let mut text = String::new();
    let mut pictures = 0;
    for input in inputs {
        match input {
            Input::Text(more) => {
                text.push_str(more);
                text.push('\n');
            }
            Input::Jpeg(_) => pictures += 1,
        }
    }
    (text, pictures)
}

/// Reads the number of a control from the latest list that has it.
fn number_of(wanted: &str, request: &Request) -> Option<u32> {
    let (role, name) = wanted.split_once('/').unwrap_or(("", wanted));
    let quoted = format!("{name:?}");
    let start = quoted.strip_suffix("*\"").unwrap_or(&quoted);
    // For example: [12] button "Send" at 100,200
    let number = |line: &str| -> Option<u32> {
        let (number, control) = line.strip_prefix('[')?.split_once("] ")?;
        let (its_role, rest) = control.split_at(control.find('"')?);
        ((role.is_empty() || its_role.trim_end() == role) && rest.starts_with(start))
            .then(|| number.parse().ok())?
    };
    request.turns.iter().rev().find_map(|turn| {
        let (text, _) = contents(turn);
        text.lines().find_map(number)
    })
}

#[async_trait::async_trait]
impl Planner for ScriptedPlanner {
    async fn plan(
        &self,
        request: &Request,
        on_text: &(dyn for<'t> Fn(&'t str) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<Reply> {
        self.requests().push(request.clone());
        let number = self.requests().len();
        let mut next = self.script.lock().unwrap().pop_front();
        while let Some(Script::Meanwhile(action, then)) = next {
            action();
            tokio::time::sleep(PLANNING).await;
            next = Some(*then);
        }
        let (text, calls) = match next {
            None | Some(Script::Meanwhile(..)) => ("The script is over.".to_owned(), Vec::new()),
            Some(Script::Say(text)) => (text, Vec::new()),
            Some(Script::SayAndCall(text, tool)) => (text, vec![(tool, json!({}))]),
            Some(Script::Fail(error)) => return Err(error),
            Some(Script::Hang) => {
                cancel.cancelled().await;
                return Err(ProviderError::Cancelled);
            }
            Some(Script::Call(calls)) => (String::new(), calls),
        };
        on_text(&text);
        let calls: Vec<_> = calls
            .into_iter()
            .enumerate()
            .map(|(index, (name, mut arguments))| {
                if let Some(fields) = arguments.as_object_mut() {
                    for value in fields.values_mut() {
                        let named = value.as_str().and_then(|text| text.strip_prefix('$'));
                        if let Some(control) = named {
                            // A control that is not there becomes an
                            // impossible number, as from a confused model.
                            *value = json!(number_of(control, request).unwrap_or(9999));
                        }
                    }
                }
                ToolCall {
                    id: format!("call_{number}_{index}"),
                    name: name.to_owned(),
                    arguments,
                }
            })
            .collect();
        Ok(Reply {
            provider: ProviderId::Compatible,
            text,
            stop: if calls.is_empty() {
                Stop::Finished
            } else {
                Stop::CallsTools
            },
            calls,
            usage: Usage {
                input: 100,
                output: 10,
                ..Usage::default()
            },
            original: Value::Null,
            timing: sky_providers::Timing::default(),
        })
    }
}

/// Always gives the same answer. `None` means it cannot be reached.
pub struct ScriptedDecider {
    answer: Option<&'static str>,
    /// How long it thinks about each question.
    takes: Duration,
    questions: Mutex<Vec<Question>>,
}

impl ScriptedDecider {
    pub fn new(answer: Option<&'static str>) -> Self {
        Self {
            answer,
            takes: Duration::ZERO,
            questions: Mutex::default(),
        }
    }

    #[must_use]
    pub fn slowly(mut self, takes: Duration) -> Self {
        self.takes = takes;
        self
    }

    pub fn questions(&self) -> MutexGuard<'_, Vec<Question>> {
        self.questions.lock().unwrap()
    }
}

#[async_trait::async_trait]
impl Decider for ScriptedDecider {
    async fn decide(
        &self,
        _model: &str,
        question: &Question,
        _cancel: &CancellationToken,
    ) -> Result<Decision> {
        self.questions().push(question.clone());
        tokio::time::sleep(self.takes).await;
        Ok(Decision {
            answer: self.answer.ok_or(ProviderError::Unreachable)?,
            usage: Usage::default(),
            timing: sky_providers::Timing::default(),
        })
    }
}
