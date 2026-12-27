//! The chat completions format, which OpenRouter and local servers speak.
//! <https://openrouter.ai/docs/api/reference/overview>
//! <https://docs.ollama.com/api/openai-compatibility>

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::{
    Input, ModelInfo, Price, ProviderError, ProviderId, Reply, Request, Result, Stop, ToolCall,
    Turn, Usage,
    types::Timing,
    wire::{
        Decoder, Plain, arguments, calls_for, count, error_from_status, jpeg_address, list, text,
    },
};

pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/";
/// OpenRouter lists its models without a key, so keys are checked here.
pub const OPENROUTER_KEY_PATH: &str = "key";
pub const REPLY_PATH: &str = "chat/completions";

pub fn body(provider: ProviderId, request: &Request) -> Value {
    let mut messages = Vec::new();
    if !request.system.is_empty() {
        messages.push(json!({ "role": "system", "content": request.system }));
    }
    for turn in &request.turns {
        add_turn(&mut messages, provider, turn);
    }

    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens,
        "stream": true,
        "stream_options": { "include_usage": true },
        "messages": messages,
    });
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.schema,
                    },
                })
            })
            .collect();
        // Some local servers refuse settings they do not know.
        if provider == ProviderId::OpenRouter {
            body["parallel_tool_calls"] = json!(false);
        }
    }
    if let Some(schema) = &request.answer_schema {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": { "name": "answer", "strict": true, "schema": schema },
        });
    }
    body
}

fn add_turn(messages: &mut Vec<Value>, provider: ProviderId, turn: &Turn) {
    match turn {
        Turn::User(content) => {
            messages.push(json!({ "role": "user", "content": parts(content) }));
        }
        Turn::Model(reply) if reply.provider == provider => messages.push(reply.original.clone()),
        Turn::Model(reply) => {
            let plain = Plain::from(reply);
            messages.push(assistant(
                plain.text,
                &plain.calls.iter().collect::<Vec<_>>(),
            ));
        }
        Turn::ToolResults(results) => {
            // Tool messages only hold text, so pictures follow in a message
            // of their own, after all results.
            let mut pictures = Vec::new();
            for result in results {
                let mut words = Vec::new();
                for input in &result.content {
                    match input {
                        Input::Text(text) => words.push(text.as_str()),
                        Input::Jpeg(_) => pictures.push(input.clone()),
                    }
                }
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": result.call_id,
                    "content": words.join("\n"),
                }));
            }
            if !pictures.is_empty() {
                messages.push(json!({ "role": "user", "content": parts(&pictures) }));
            }
        }
    }
}

fn assistant(content: &str, calls: &[&ToolCall]) -> Value {
    let mut message = json!({ "role": "assistant", "content": content });
    if !calls.is_empty() {
        message["tool_calls"] = calls
            .iter()
            .map(|call| {
                json!({
                    "id": call.id,
                    "type": "function",
                    "function": { "name": call.name, "arguments": call.arguments.to_string() },
                })
            })
            .collect();
    }
    message
}

fn parts(content: &[Input]) -> Vec<Value> {
    content
        .iter()
        .map(|input| match input {
            Input::Text(text) => json!({ "type": "text", "text": text }),
            Input::Jpeg(bytes) => {
                json!({ "type": "image_url", "image_url": { "url": jpeg_address(bytes) } })
            }
        })
        .collect()
}

pub fn models(body: &Value) -> Vec<ModelInfo> {
    list(body, "/data")
        .iter()
        .map(|model| {
            let id = text(model, "/id");
            let name = Some(text(model, "/name"))
                .filter(|name| !name.is_empty())
                .unwrap_or(id);
            // Only OpenRouter describes its models.
            let has = |pointer: &str, wanted: &str| {
                let values = model.pointer(pointer)?.as_array()?;
                Some(values.iter().any(|value| value == wanted))
            };
            ModelInfo {
                id: id.to_owned(),
                name: name.to_owned(),
                vision: has("/architecture/input_modalities", "image"),
                tools: has("/supported_parameters", "tools"),
                audio: has("/architecture/input_modalities", "audio"),
                price: price(model),
            }
        })
        .collect()
}

/// OpenRouter gives dollars for one token, as text.
fn price(model: &Value) -> Option<Price> {
    let dollars = |name: &str| {
        let price: f64 = text(model, &format!("/pricing/{name}")).parse().ok()?;
        // Rounding hides the noise of multiplying decimals. A negative price
        // means it depends on the model a router picks.
        (price >= 0.0).then(|| (price * 1e12).round() / 1e6)
    };
    let input = dollars("prompt")?;
    Some(Price {
        input,
        output: dollars("completion")?,
        cached_input: dollars("input_cache_read").unwrap_or(input),
        cache_write: dollars("input_cache_write").unwrap_or(input),
    })
}

pub fn error(status: u16, body: &Value) -> ProviderError {
    // Errors during a reply come with status 200 and the real one inside.
    let status = u16::try_from(count(body, "/error/code"))
        .ok()
        .filter(|code| *code >= 400)
        .unwrap_or(status);
    error_from_status(status, text(body, "/error/message"))
}

pub struct ChatDecoder {
    provider: ProviderId,
    text: String,
    calls: BTreeMap<u64, PartialCall>,
    /// OpenRouter's record of the model's thinking.
    reasoning: Vec<Map<String, Value>>,
    finish: Option<String>,
    usage: Usage,
}

#[derive(Default)]
struct PartialCall {
    id: String,
    name: String,
    arguments: String,
}

impl ChatDecoder {
    pub fn new(provider: ProviderId) -> Self {
        Self {
            provider,
            text: String::new(),
            calls: BTreeMap::new(),
            reasoning: Vec::new(),
            finish: None,
            usage: Usage::default(),
        }
    }

    /// Joins pieces of the same part, so it can be sent back as one.
    fn add_reasoning(&mut self, piece: &Value) {
        let Some(piece) = piece.as_object() else {
            return;
        };
        let same = |part: &&mut Map<String, Value>| {
            piece.get("index").is_some()
                && part.get("index") == piece.get("index")
                && part.get("type") == piece.get("type")
        };
        let Some(part) = self.reasoning.last_mut().filter(same) else {
            self.reasoning.push(piece.clone());
            return;
        };
        for (name, value) in piece {
            let joined = match (name.as_str(), part.get(name), value) {
                (_, Some(_), Value::Null) => continue,
                ("text" | "summary" | "data", Some(Value::String(start)), Value::String(end)) => {
                    json!(format!("{start}{end}"))
                }
                _ => value.clone(),
            };
            part.insert(name.clone(), joined);
        }
    }
}

impl Decoder for ChatDecoder {
    fn event(&mut self, data: &Value, on_text: &(dyn Fn(&str) + Send + Sync)) -> Result<bool> {
        if data.get("error").is_some_and(|error| !error.is_null()) {
            return Err(error(500, data));
        }
        if let Some(usage) = data.get("usage").filter(|usage| usage.is_object()) {
            let cached_input = count(usage, "/prompt_tokens_details/cached_tokens");
            let cache_write = count(usage, "/prompt_tokens_details/cache_write_tokens");
            self.usage = Usage {
                // Cached tokens are counted as prompt tokens too.
                input: count(usage, "/prompt_tokens").saturating_sub(cached_input + cache_write),
                cached_input,
                cache_write,
                output: count(usage, "/completion_tokens"),
                reported_cost: usage["cost"].as_f64(),
            };
        }

        let choice = &data["choices"][0];
        let piece = text(choice, "/delta/content");
        if !piece.is_empty() {
            self.text.push_str(piece);
            on_text(piece);
        }
        for piece in list(choice, "/delta/reasoning_details") {
            self.add_reasoning(piece);
        }
        for call in list(choice, "/delta/tool_calls") {
            let partial = self.calls.entry(count(call, "/index")).or_default();
            // Only the first piece has the identifier and the name.
            partial.id.push_str(text(call, "/id"));
            partial.name.push_str(text(call, "/function/name"));
            partial
                .arguments
                .push_str(text(call, "/function/arguments"));
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish = Some(reason.to_owned());
        }
        // The usage follows the last piece, so wait for the closing [DONE].
        Ok(false)
    }

    fn finish(self: Box<Self>) -> Result<Reply> {
        let stop = match self.finish.as_deref() {
            None => return Err(ProviderError::Interrupted),
            Some("content_filter") => return Err(ProviderError::Declined),
            Some("error") => return Err(ProviderError::Overloaded),
            Some("length") => Stop::TooLong,
            // Some local servers say "stop" even when they call a tool.
            Some(_) if !self.calls.is_empty() => Stop::CallsTools,
            Some(_) => Stop::Finished,
        };
        let mut calls = Vec::new();
        if stop == Stop::CallsTools {
            for (index, partial) in self.calls {
                calls.push(ToolCall {
                    // Some local servers leave the identifier out.
                    id: if partial.id.is_empty() {
                        format!("call_{index}")
                    } else {
                        partial.id
                    },
                    name: partial.name,
                    arguments: arguments(&partial.arguments)?,
                });
            }
        }

        let mut original = assistant(&self.text, &calls.iter().collect::<Vec<_>>());
        if !self.reasoning.is_empty() {
            original["reasoning_details"] = json!(self.reasoning);
        }
        Ok(Reply {
            provider: self.provider,
            text: self.text,
            calls: calls_for(stop, calls),
            stop,
            usage: self.usage,
            original,
            timing: Timing::default(),
        })
    }
}
