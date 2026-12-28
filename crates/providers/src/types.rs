use std::{fmt, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Price;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderId {
    Anthropic,
    OpenAi,
    OpenRouter,
    /// Speaks and hears, and does nothing else.
    ElevenLabs,
    /// Any server that speaks OpenAI's chat format, such as Ollama.
    Compatible,
}

impl ProviderId {
    pub const ALL: [Self; 5] = [
        Self::Anthropic,
        Self::OpenAi,
        Self::OpenRouter,
        Self::ElevenLabs,
        Self::Compatible,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Anthropic => "Anthropic",
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
            Self::ElevenLabs => "ElevenLabs",
            Self::Compatible => "Your server",
        }
    }

    /// Whether its models can plan and decide.
    #[must_use]
    pub const fn thinks(self) -> bool {
        !matches!(self, Self::ElevenLabs)
    }
}

/// Everything a model sees for one reply.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub model: String,
    pub system: String,
    pub turns: Vec<Turn>,
    pub tools: Vec<Tool>,
    /// A JSON schema the reply must match. Only for replies without tools.
    pub answer_schema: Option<Value>,
    /// Includes the model's thinking, so leave room for it.
    pub max_tokens: u32,
}

#[derive(Debug, Clone)]
pub enum Turn {
    User(Vec<Input>),
    Model(Reply),
    ToolResults(Vec<ToolResult>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Text(String),
    Jpeg(Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// The JSON schema of its arguments.
    pub schema: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// Not checked against the schema. Do that before acting on it.
    pub arguments: Value,
}

#[derive(Debug, Clone)]
pub struct ToolResult {
    pub call_id: String,
    pub content: Vec<Input>,
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Finished,
    /// Run the calls, then send their results.
    CallsTools,
    /// Reached `max_tokens`. The reply is incomplete.
    TooLong,
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub provider: ProviderId,
    pub text: String,
    /// Empty unless `stop` is `CallsTools`.
    pub calls: Vec<ToolCall>,
    pub stop: Stop,
    pub usage: Usage,
    /// The reply in the provider's own format, which it needs back unchanged
    /// to continue its reasoning.
    pub original: Value,
    pub timing: Timing,
}

impl Reply {
    /// Whether the provider only takes this back with everything before it unchanged. Newer
    /// models of Anthropic tie their thinking to the conversation that it came from.
    /// <https://platform.claude.com/docs/en/build-with-claude/extended-thinking>
    #[must_use]
    pub fn needs_its_history(&self) -> bool {
        self.provider == ProviderId::Anthropic
            && self.original.as_array().is_some_and(|blocks| {
                let kind = |block: &Value| block["type"].as_str().map(str::to_owned);
                blocks
                    .iter()
                    .filter_map(kind)
                    .any(|kind| kind.contains("thinking"))
            })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Timing {
    /// From sending the request to the first data.
    pub first: Duration,
    pub total: Duration,
}

/// Token counts. The four kinds do not overlap.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    pub input: u64,
    pub cached_input: u64,
    pub cache_write: u64,
    pub output: u64,
    /// What the provider says this cost, in dollars.
    pub reported_cost: Option<f64>,
}

/// A model the user can choose. `None` means the provider does not say.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub vision: Option<bool>,
    pub tools: Option<bool>,
    pub audio: Option<bool>,
    pub price: Option<Price>,
}

/// What someone said, as text.
#[derive(Clone, PartialEq)]
pub struct Transcript {
    pub text: String,
    pub usage: Usage,
    pub timing: Timing,
}

/// What someone said does not belong in a log.
impl fmt::Debug for Transcript {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Transcript")
            .field("characters", &self.text.chars().count())
            .field("usage", &self.usage)
            .field("timing", &self.timing)
            .finish()
    }
}

/// A voice the user can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    /// Such as "Warm, Indian, female". Empty if nothing is known.
    pub about: String,
}

/// What saying a text took.
#[derive(Debug, Clone, PartialEq)]
pub struct Spoken {
    /// The model that spoke.
    pub model: &'static str,
    /// What was billed, if it says. The quick model bills half a character for
    /// each letter.
    pub characters: Option<u64>,
    /// Has no tokens, only the cost.
    pub usage: Usage,
    pub timing: Timing,
}

/// A question with a fixed set of answers.
#[derive(Debug, Clone)]
pub struct Question {
    pub instructions: String,
    pub facts: String,
    pub answers: Vec<&'static str>,
}

#[derive(Debug, Clone)]
pub struct Decision {
    pub answer: &'static str,
    pub usage: Usage,
    pub timing: Timing,
}
