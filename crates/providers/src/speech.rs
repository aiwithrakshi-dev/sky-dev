//! Speech-to-text, in the two ways providers take sound: OpenAI and servers
//! that follow it as a form with a file in it, OpenRouter as JSON.

use std::hash::{BuildHasher, RandomState};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

use crate::{
    ModelInfo, ProviderError, ProviderId, Result, Usage,
    wire::{count, list, text},
};

pub const PATH: &str = "audio/transcriptions";
/// OpenRouter lists these apart from the models that chat.
pub const OPENROUTER_MODELS_PATH: &str = "audio/transcriptions/models";

/// What `multipart/form-data` asks for between and after the parts.
const LINE: &str = "\r\n";

/// A form, ready to send.
pub struct Form {
    pub content_type: String,
    pub body: Vec<u8>,
}

/// The form OpenAI takes a sound file in. The reply to it is JSON.
pub fn openai_form(provider: ProviderId, model: &str, language: Option<&str>, wav: &[u8]) -> Form {
    let mut fields = vec![("model", model)];
    fields.extend(language.map(|language| (language_field(provider, model), language)));
    form(&fields, "speech.wav", "audio/wav", wav)
}

/// OpenAI's newest model takes several languages, and refuses the field that
/// all the others have.
/// <https://developers.openai.com/api/docs/guides/speech-to-text>
fn language_field(provider: ProviderId, model: &str) -> &'static str {
    if provider == ProviderId::OpenAi && model.starts_with("gpt-transcribe") {
        "languages[]"
    } else {
        "language"
    }
}

/// A form with these fields and a file in it. Servers may tell the kind of
/// sound from the ending of `name`.
pub fn form(fields: &[(&str, &str)], name: &str, kind: &str, file: &[u8]) -> Form {
    let mut parts: Vec<&[u8]> = fields.iter().map(|(_, value)| value.as_bytes()).collect();
    parts.push(file);
    let boundary = boundary(&parts);
    let mut body = Vec::with_capacity(file.len() + 1024);
    let mut add = |text: &str| body.extend_from_slice(text.as_bytes());
    for (field, value) in fields {
        add(&format!("--{boundary}{LINE}"));
        add(&format!(
            "Content-Disposition: form-data; name=\"{field}\"{LINE}{LINE}{value}{LINE}"
        ));
    }
    add(&format!("--{boundary}{LINE}"));
    add(&format!(
        "Content-Disposition: form-data; name=\"file\"; filename=\"{name}\"{LINE}"
    ));
    add(&format!("Content-Type: {kind}{LINE}{LINE}"));
    body.extend_from_slice(file);
    body.extend_from_slice(format!("{LINE}--{boundary}--{LINE}").as_bytes());
    Form {
        content_type: format!("multipart/form-data; boundary={boundary}"),
        body,
    }
}

/// A line that separates the parts of a form may not be in any of them.
fn boundary(parts: &[&[u8]]) -> String {
    let random = RandomState::new();
    let candidates = (0_u64..).map(|attempt| format!("sky-dev-{:016x}", random.hash_one(attempt)));
    first_unused(candidates, parts)
}

fn first_unused(mut candidates: impl Iterator<Item = String>, parts: &[&[u8]]) -> String {
    candidates
        .find(|candidate| {
            let candidate = candidate.as_bytes();
            !parts.iter().any(|part| {
                part.windows(candidate.len())
                    .any(|window| window == candidate)
            })
        })
        .unwrap_or_default()
}

pub fn openrouter_body(model: &str, language: Option<&str>, wav: &[u8]) -> Value {
    let mut body = json!({
        "model": model,
        "input_audio": { "data": BASE64_STANDARD.encode(wav), "format": "wav" },
    });
    if let Some(language) = language {
        body["language"] = json!(language);
    }
    body
}

/// What was said, and what it cost. Silence comes back as an empty text.
pub fn transcript(body: &Value) -> Result<(String, Usage)> {
    let said = body
        .get("text")
        .and_then(Value::as_str)
        .ok_or(ProviderError::Unreadable)?;
    let usage = Usage {
        // Some models are billed by the second and count no tokens.
        input: count(body, "/usage/input_tokens"),
        output: count(body, "/usage/output_tokens"),
        // Only OpenRouter says.
        reported_cost: body.pointer("/usage/cost").and_then(Value::as_f64),
        ..Usage::default()
    };
    Ok((said.trim().to_owned(), usage))
}

/// OpenAI lists all its models together and does not say what each is for.
/// Models that label who is speaking, or that only work in a live call, are
/// used in another way.
pub fn hears(id: &str) -> bool {
    let id = id.to_lowercase();
    (id.contains("transcribe") || id.contains("whisper"))
        && !id.contains("diarize")
        && !id.contains("realtime")
}

/// OpenRouter's own list of models that turn speech into text.
pub fn openrouter_models(body: &Value) -> Vec<ModelInfo> {
    list(body, "/data")
        .iter()
        .map(|model| {
            let id = text(model, "/id");
            let name = Some(text(model, "/name"))
                .filter(|name| !name.is_empty())
                .unwrap_or(id);
            ModelInfo {
                id: id.to_owned(),
                name: name.to_owned(),
                vision: None,
                tools: None,
                audio: Some(true),
                // The list has no prices. Each reply says what it cost.
                price: None,
            }
        })
        .filter(|model| !model.id.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_holds_the_fields_and_the_file() {
        let wav = [b'R', b'I', b'F', b'F', 0, 255, 13, 10];
        let form = openai_form(ProviderId::OpenAi, "whisper-1", Some("hi"), &wav);
        let boundary = form
            .content_type
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap();
        assert!(boundary.len() > 16, "{boundary}");

        let mut expected = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\nhi\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\n\
             Content-Type: audio/wav\r\n\r\n"
        )
        .into_bytes();
        expected.extend_from_slice(&wav);
        expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        assert_eq!(form.body, expected);
    }

    #[test]
    fn each_model_is_told_the_language_in_its_own_way() {
        for (provider, model, field) in [
            (ProviderId::OpenAi, "gpt-transcribe", "languages[]"),
            (ProviderId::OpenAi, "gpt-4o-mini-transcribe", "language"),
            (ProviderId::OpenAi, "whisper-1", "language"),
            (ProviderId::Compatible, "whisper-large-v3", "language"),
        ] {
            assert_eq!(language_field(provider, model), field, "{model}");
        }
        let form = openai_form(ProviderId::OpenAi, "whisper-1", None, b"");
        assert!(!String::from_utf8_lossy(&form.body).contains("language"));
    }

    #[test]
    fn the_separator_is_never_part_of_what_it_separates() {
        let sound = "sound".as_bytes();
        assert_ne!(boundary(&[sound]), boundary(&[sound]));
        let candidates = ["in-the-model", "in-the-sound", "free", "also-free"].map(str::to_owned);
        assert_eq!(
            first_unused(
                candidates.into_iter(),
                &[
                    "an in-the-model name".as_bytes(),
                    "with in-the-sound in it".as_bytes()
                ]
            ),
            "free"
        );
    }

    #[test]
    fn openrouter_takes_the_sound_as_text() {
        assert_eq!(
            openrouter_body("openai/whisper-1", Some("kn"), &[1, 2, 3]),
            json!({
                "model": "openai/whisper-1",
                "language": "kn",
                "input_audio": { "data": "AQID", "format": "wav" },
            })
        );
    }

    #[test]
    fn what_was_said_is_read_with_what_it_cost() {
        // Billed by tokens, by the second, and with the cost given.
        for (body, expected) in [
            (
                json!({
                    "text": " Open the calculator. ",
                    "usage": { "type": "tokens", "input_tokens": 14, "output_tokens": 6, "total_tokens": 20 },
                }),
                Usage {
                    input: 14,
                    output: 6,
                    ..Usage::default()
                },
            ),
            (
                json!({ "text": "Open the calculator.", "usage": { "type": "duration", "seconds": 3 } }),
                Usage::default(),
            ),
            (
                json!({ "text": "Open the calculator.", "usage": { "seconds": 2.5, "cost": 0.00025 } }),
                Usage {
                    reported_cost: Some(0.00025),
                    ..Usage::default()
                },
            ),
            (json!({ "text": "Open the calculator." }), Usage::default()),
        ] {
            assert_eq!(
                transcript(&body),
                Ok(("Open the calculator.".to_owned(), expected))
            );
        }
    }

    #[test]
    fn silence_is_an_empty_text_and_no_text_is_an_error() {
        assert_eq!(
            transcript(&json!({ "text": "" })),
            Ok((String::new(), Usage::default()))
        );
        for body in [json!({}), json!({ "text": null }), json!([1]), json!("hi")] {
            assert_eq!(transcript(&body), Err(ProviderError::Unreadable));
        }
    }

    #[test]
    fn only_models_for_recorded_speech_are_offered() {
        for id in [
            "whisper-1",
            "gpt-transcribe",
            "gpt-4o-mini-transcribe",
            "Whisper-Large-v3",
        ] {
            assert!(hears(id), "{id}");
        }
        for id in [
            "gpt-5",
            "tts-1",
            "gpt-4o-transcribe-diarize",
            "gpt-realtime-whisper",
            "text-embedding-3-small",
        ] {
            assert!(!hears(id), "{id}");
        }
    }
}
