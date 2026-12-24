//! OpenAI's Responses API. Its newest models only use tools through this one.
//! <https://developers.openai.com/api/reference/resources/responses>

use serde_json::{Value, json};

use crate::{
    Input, ModelInfo, Price, ProviderError, ProviderId, Reply, Request, Result, Stop, ToolCall,
    Turn, Usage,
    types::Timing,
    wire::{
        Decoder, Plain, arguments, calls_for, count, error_from_status, jpeg_address, list, text,
    },
};

pub const BASE_URL: &str = "https://api.openai.com/v1/";
pub const REPLY_PATH: &str = "responses";

pub fn body(request: &Request) -> Value {
    let mut body = json!({
        "model": request.model,
        "max_output_tokens": request.max_tokens,
        "stream": true,
        // OpenAI keeps replies for 30 days otherwise.
        "store": false,
        "input": request.turns.iter().flat_map(items).collect::<Vec<_>>(),
    });
    if !request.system.is_empty() {
        body["instructions"] = json!(request.system);
    }
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.schema,
                    "strict": false,
                })
            })
            .collect();
        // Several calls may come in one reply. The agent still checks each
        // one before it happens.
        body["parallel_tool_calls"] = json!(true);
    }
    if let Some(schema) = &request.answer_schema {
        body["text"] = json!({
            "format": { "type": "json_schema", "name": "answer", "strict": true, "schema": schema }
        });
    }
    body
}

fn items(turn: &Turn) -> Vec<Value> {
    match turn {
        Turn::User(content) => vec![json!({ "role": "user", "content": parts(content) })],
        Turn::Model(reply) if reply.provider == ProviderId::OpenAi => {
            list(&reply.original, "").to_vec()
        }
        Turn::Model(reply) => {
            let plain = Plain::from(reply);
            let mut items = Vec::new();
            if !plain.text.is_empty() {
                items.push(json!({ "role": "assistant", "content": plain.text }));
            }
            items.extend(plain.calls.iter().map(|call| {
                json!({
                    "type": "function_call",
                    "call_id": call.id,
                    "name": call.name,
                    "arguments": call.arguments.to_string(),
                })
            }));
            items
        }
        Turn::ToolResults(results) => results
            .iter()
            .map(|result| {
                json!({
                    "type": "function_call_output",
                    "call_id": result.call_id,
                    "output": parts(&result.content),
                })
            })
            .collect(),
    }
}

fn parts(content: &[Input]) -> Vec<Value> {
    content
        .iter()
        .map(|input| match input {
            Input::Text(text) => json!({ "type": "input_text", "text": text }),
            Input::Jpeg(bytes) => json!({
                "type": "input_image",
                "image_url": jpeg_address(bytes),
                "detail": "auto",
            }),
        })
        .collect()
}

pub fn models(body: &Value) -> Vec<ModelInfo> {
    list(body, "/data")
        .iter()
        .map(|model| {
            let id = text(model, "/id");
            ModelInfo {
                id: id.to_owned(),
                name: id.to_owned(),
                vision: None,
                tools: None,
                audio: None,
                price: Price::of(ProviderId::OpenAi, id),
            }
        })
        .collect()
}

pub fn error(status: u16, body: &Value) -> ProviderError {
    // Errors inside a stream have no `error` around them.
    let error = body.get("error").unwrap_or(body);
    let code = text(error, "/code");
    match code {
        "invalid_api_key" => ProviderError::BadKey,
        "model_not_found" => ProviderError::NoSuchModel,
        "credit_balance_exhausted" | "insufficient_quota" => ProviderError::NoCredit,
        "context_length_exceeded" => ProviderError::TooLarge,
        "rate_limit_exceeded" | "slow_down" => ProviderError::RateLimited { wait: None },
        "server_error" | "server_is_overloaded" => ProviderError::Overloaded,
        _ if code.ends_with("_limit_exceeded") || text(error, "/type") == "insufficient_quota" => {
            ProviderError::NoCredit
        }
        _ => error_from_status(status, text(error, "/message")),
    }
}

#[derive(Default)]
pub struct ResponseDecoder {
    response: Value,
}

impl Decoder for ResponseDecoder {
    fn event(&mut self, data: &Value, on_text: &(dyn Fn(&str) + Send + Sync)) -> Result<bool> {
        match text(data, "/type") {
            "response.output_text.delta" => on_text(text(data, "/delta")),
            // Both carry the whole reply, so the pieces need no collecting.
            "response.completed" | "response.incomplete" => {
                self.response = data["response"].clone();
                return Ok(true);
            }
            "response.failed" => return Err(error(0, &data["response"])),
            "error" => return Err(error(0, data)),
            _ => {}
        }
        Ok(false)
    }

    fn finish(self: Box<Self>) -> Result<Reply> {
        let response = self.response;
        let mut reply_text = String::new();
        let mut calls = Vec::new();
        let complete = match (
            text(&response, "/status"),
            text(&response, "/incomplete_details/reason"),
        ) {
            ("completed", _) => true,
            (_, "content_filter") => return Err(ProviderError::Declined),
            (_, "max_output_tokens") => false,
            _ => return Err(ProviderError::Interrupted),
        };

        for item in list(&response, "/output") {
            match text(item, "/type") {
                "message" => {
                    for part in list(item, "/content") {
                        match text(part, "/type") {
                            "output_text" => reply_text.push_str(text(part, "/text")),
                            "refusal" => return Err(ProviderError::Declined),
                            _ => {}
                        }
                    }
                }
                // Arguments may be cut off in an incomplete reply.
                "function_call" if complete => calls.push(ToolCall {
                    id: text(item, "/call_id").to_owned(),
                    name: text(item, "/name").to_owned(),
                    arguments: arguments(text(item, "/arguments"))?,
                }),
                _ => {}
            }
        }
        let stop = match (complete, calls.is_empty()) {
            (false, _) => Stop::TooLong,
            (true, false) => Stop::CallsTools,
            (true, true) => Stop::Finished,
        };

        let cached_input = count(&response, "/usage/input_tokens_details/cached_tokens");
        let cache_write = count(&response, "/usage/input_tokens_details/cache_write_tokens");
        Ok(Reply {
            provider: ProviderId::OpenAi,
            text: reply_text,
            calls: calls_for(stop, calls),
            stop,
            usage: Usage {
                // OpenAI counts cached tokens as input too.
                input: count(&response, "/usage/input_tokens")
                    .saturating_sub(cached_input + cache_write),
                cached_input,
                cache_write,
                output: count(&response, "/usage/output_tokens"),
                reported_cost: None,
            },
            original: response["output"].clone(),
            timing: Timing::default(),
        })
    }
}
