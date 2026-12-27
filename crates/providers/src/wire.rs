//! What the wire formats have in common.

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

use crate::{ProviderError, Reply, Result, Stop, ToolCall};

/// Puts a streamed reply back together.
pub trait Decoder: Send {
    /// Takes the data of one event. Returns whether the reply is complete.
    fn event(&mut self, data: &Value, on_text: &(dyn Fn(&str) + Send + Sync)) -> Result<bool>;

    /// Call once `event` has returned true.
    fn finish(self: Box<Self>) -> Result<Reply>;
}

/// The meaning of an HTTP status, for errors without a known type.
pub fn error_from_status(status: u16, message: &str) -> ProviderError {
    match status {
        401 => ProviderError::BadKey,
        402 => ProviderError::NoCredit,
        403 => ProviderError::NotAllowed,
        404 => ProviderError::NoSuchModel,
        408 | 504 => ProviderError::TimedOut,
        413 => ProviderError::TooLarge,
        429 => ProviderError::RateLimited { wait: None },
        500.. => ProviderError::Overloaded,
        _ => ProviderError::Rejected(message.to_owned()),
    }
}

pub fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value.pointer(pointer).and_then(Value::as_str).unwrap_or("")
}

pub fn count(value: &Value, pointer: &str) -> u64 {
    value
        .pointer(pointer)
        .and_then(Value::as_u64)
        .unwrap_or_default()
}

pub fn list<'a>(value: &'a Value, pointer: &str) -> &'a [Value] {
    value
        .pointer(pointer)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Cuts a text that is longer than `most` letters.
pub fn shorten(mut text: String, most: usize) -> String {
    if let Some((end, _)) = text.char_indices().nth(most) {
        text.truncate(end);
        text.push('…');
    }
    text
}

pub fn jpeg_address(bytes: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(bytes))
}

/// A tool without arguments may come with an empty text.
pub fn arguments(text: &str) -> Result<Value> {
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str(text) {
        Ok(arguments @ Value::Object(_)) => Ok(arguments),
        _ => Err(ProviderError::Unreadable),
    }
}

/// Tool calls may only be run from a complete reply.
pub fn calls_for(stop: Stop, calls: Vec<ToolCall>) -> Vec<ToolCall> {
    if stop == Stop::CallsTools {
        calls
    } else {
        Vec::new()
    }
}

/// An assistant message of another provider, as plain text and calls.
pub struct Plain<'a> {
    pub text: &'a str,
    pub calls: &'a [ToolCall],
}

impl<'a> From<&'a Reply> for Plain<'a> {
    fn from(reply: &'a Reply) -> Self {
        Self {
            text: &reply.text,
            calls: &reply.calls,
        }
    }
}
