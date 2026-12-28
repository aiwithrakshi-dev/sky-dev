//! Anthropic's Messages API.
//! <https://platform.claude.com/docs/en/api/messages>

use std::collections::BTreeMap;

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

use crate::{
    Input, ModelInfo, Price, ProviderError, ProviderId, Reply, Request, Result, Stop, ToolCall,
    Turn, Usage,
    types::Timing,
    wire::{Decoder, Plain, arguments, calls_for, count, error_from_status, list, text},
};

pub const BASE_URL: &str = "https://api.anthropic.com/v1/";
pub const VERSION: &str = "2026-10-21";
/// The largest page there is, so one request is enough.
pub const MODELS_PATH: &str = "models?limit=1000";
pub const REPLY_PATH: &str = "messages";

pub fn body(request: &Request) -> Value {
    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens,
        "stream": true,
        "messages": request.turns.iter().map(message).collect::<Vec<_>>(),
    });
    // What stays the same is read again at a tenth of the price. Whoever is asked next leaves
    // out the pictures and lists of now, so writing those down would only cost more: it goes
    // as far as the last reply. If nothing may be left out, everything stays the same.
    let is_whole = |turn: &Turn| matches!(turn, Turn::Model(reply) if reply.needs_its_history());
    if request.turns.iter().any(is_whole) {
        body["cache_control"] = kept();
    } else if let Some(last) = request
        .turns
        .iter()
        .rposition(|turn| matches!(turn, Turn::Model(_)))
        && let Some(block) = body["messages"][last]["content"]
            .as_array_mut()
            .and_then(|blocks| blocks.last_mut())
        // An empty text cannot be kept.
        && (block["type"] == "tool_use" || !text(block, "/text").is_empty())
    {
        block["cache_control"] = kept();
    }
    if !request.system.is_empty() {
        // The tools come before it, so they are kept along with it.
        body["system"] = json!([{
            "type": "text",
            "text": request.system,
            "cache_control": kept(),
        }]);
    }
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.schema,
                })
            })
            .collect();
        // Several calls may come in one reply. The agent still checks each
        // one before it happens.
        body["tool_choice"] = json!({ "type": "auto" });
    }
    if let Some(schema) = &request.answer_schema {
        body["output_config"] = json!({ "format": { "type": "json_schema", "schema": schema } });
    }
    body
}

fn kept() -> Value {
    json!({ "type": "ephemeral" })
}

fn message(turn: &Turn) -> Value {
    match turn {
        Turn::User(content) => json!({ "role": "user", "content": blocks(content) }),
        Turn::Model(reply) if reply.provider == ProviderId::Anthropic => {
            json!({ "role": "assistant", "content": reply.original })
        }
        Turn::Model(reply) => {
            let plain = Plain::from(reply);
            let mut content = Vec::new();
            if !plain.text.is_empty() {
                content.push(json!({ "type": "text", "text": plain.text }));
            }
            content.extend(plain.calls.iter().map(|call| {
                json!({
                    "type": "tool_use",
                    "id": call.id,
                    "name": call.name,
                    "input": call.arguments,
                })
            }));
            json!({ "role": "assistant", "content": content })
        }
        Turn::ToolResults(results) => {
            let mut content = Vec::new();
            // The result of a failed call may only hold text. The picture that shows how it
            // looks now stands behind all the results, where they have to be first.
            let mut pictures = Vec::new();
            for result in results {
                let is_apart = |input: &&Input| result.failed && matches!(input, Input::Jpeg(_));
                let (apart, inside): (Vec<_>, Vec<_>) = result.content.iter().partition(is_apart);
                pictures.extend(blocks(apart));
                content.push(json!({
                    "type": "tool_result",
                    "tool_use_id": result.call_id,
                    "content": blocks(inside),
                    "is_error": result.failed,
                }));
            }
            content.extend(pictures);
            json!({ "role": "user", "content": content })
        }
    }
}

fn blocks<'a>(content: impl IntoIterator<Item = &'a Input>) -> Vec<Value> {
    content
        .into_iter()
        .map(|input| match input {
            Input::Text(text) => json!({ "type": "text", "text": text }),
            Input::Jpeg(bytes) => json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": "image/jpeg",
                    "data": BASE64_STANDARD.encode(bytes),
                },
            }),
        })
        .collect()
}

pub fn models(body: &Value) -> Vec<ModelInfo> {
    let supports = |model: &Value, name: &str| {
        model
            .pointer(&format!("/capabilities/{name}/supported"))
            .and_then(Value::as_bool)
    };
    list(body, "/data")
        .iter()
        .map(|model| {
            let id = text(model, "/id");
            ModelInfo {
                id: id.to_owned(),
                name: text(model, "/display_name").to_owned(),
                vision: supports(model, "image_input"),
                // Every Claude model can use tools and none accepts audio, so
                // the list does not mention either.
                tools: Some(true),
                audio: Some(false),
                price: Price::of(ProviderId::Anthropic, id),
            }
        })
        .collect()
}

pub fn error(status: u16, body: &Value) -> ProviderError {
    match text(body, "/error/type") {
        "authentication_error" => ProviderError::BadKey,
        "billing_error" => ProviderError::NoCredit,
        "permission_error" => ProviderError::NotAllowed,
        "not_found_error" => ProviderError::NoSuchModel,
        "request_too_large" => ProviderError::TooLarge,
        "rate_limit_error"
            if text(body, "/error/details/error_code") == "enforced_spend_limit_reached" =>
        {
            ProviderError::NoCredit
        }
        "rate_limit_error" => ProviderError::RateLimited { wait: None },
        "api_error" | "overloaded_error" => ProviderError::Overloaded,
        "timeout_error" => ProviderError::TimedOut,
        _ => error_from_status(status, text(body, "/error/message")),
    }
}

#[derive(Default)]
pub struct MessageDecoder {
    blocks: BTreeMap<u64, Value>,
    /// Tool arguments arrive as pieces of JSON text.
    arguments: BTreeMap<u64, String>,
    stop: Option<String>,
    usage: Usage,
}

impl Decoder for MessageDecoder {
    fn event(&mut self, data: &Value, on_text: &(dyn Fn(&str) + Send + Sync)) -> Result<bool> {
        let index = count(data, "/index");
        match text(data, "/type") {
            "message_start" => self.count_usage(&data["message"]["usage"]),
            "content_block_start" => {
                self.blocks.insert(index, data["content_block"].clone());
            }
            "content_block_delta" => self.add(index, &data["delta"], on_text),
            "message_delta" => {
                self.stop = Some(text(data, "/delta/stop_reason").to_owned());
                self.count_usage(&data["usage"]);
            }
            "message_stop" => return Ok(true),
            "error" => return Err(error(0, data)),
            // Pings, ends of blocks, and events added later.
            _ => {}
        }
        Ok(false)
    }

    fn finish(mut self: Box<Self>) -> Result<Reply> {
        let stop = match self.stop.as_deref() {
            Some("tool_use") => Stop::CallsTools,
            Some("max_tokens" | "model_context_window_exceeded") => Stop::TooLong,
            Some("refusal") => return Err(ProviderError::Declined),
            Some("schema_enforcement_failed") => return Err(ProviderError::Unreadable),
            Some(_) => Stop::Finished,
            None => return Err(ProviderError::Interrupted),
        };

        let mut reply_text = String::new();
        let mut calls = Vec::new();
        for (index, block) in &mut self.blocks {
            match text(block, "/type") {
                "text" => reply_text.push_str(text(block, "/text")),
                // Arguments may be cut off unless the reply ended with calls.
                "tool_use" if stop == Stop::CallsTools => {
                    let pieces = self.arguments.get(index).map_or("", String::as_str);
                    if !pieces.is_empty() {
                        block["input"] = arguments(pieces)?;
                    }
                    calls.push(ToolCall {
                        id: text(block, "/id").to_owned(),
                        name: text(block, "/name").to_owned(),
                        arguments: block["input"].clone(),
                    });
                }
                _ => {}
            }
        }
        Ok(Reply {
            provider: ProviderId::Anthropic,
            text: reply_text,
            calls: calls_for(stop, calls),
            stop,
            usage: self.usage,
            original: self.blocks.into_values().collect(),
            timing: Timing::default(),
        })
    }
}

impl MessageDecoder {
    fn add(&mut self, index: u64, delta: &Value, on_text: &(dyn Fn(&str) + Send + Sync)) {
        let (field, piece) = match text(delta, "/type") {
            "text_delta" => ("text", text(delta, "/text")),
            "thinking_delta" => ("thinking", text(delta, "/thinking")),
            "signature_delta" => ("signature", text(delta, "/signature")),
            "input_json_delta" => {
                self.arguments
                    .entry(index)
                    .or_default()
                    .push_str(text(delta, "/partial_json"));
                return;
            }
            _ => return,
        };
        let Some(block) = self.blocks.get_mut(&index) else {
            return;
        };
        let whole = format!("{}{piece}", text(block, &format!("/{field}")));
        block[field] = json!(whole);
        if field == "text" && !piece.is_empty() {
            on_text(piece);
        }
    }

    /// Later counts replace earlier ones, and may leave some out.
    fn count_usage(&mut self, usage: &Value) {
        let update = |field: &mut u64, name: &str| {
            if let Some(number) = usage[name].as_u64() {
                *field = number;
            }
        };
        update(&mut self.usage.input, "input_tokens");
        update(&mut self.usage.cached_input, "cache_read_input_tokens");
        update(&mut self.usage.cache_write, "cache_creation_input_tokens");
        update(&mut self.usage.output, "output_tokens");
    }
}
