//! ElevenLabs says text aloud and turns speech into text. Nothing here thinks.
//! <https://elevenlabs.io/docs/api-reference/introduction>

use std::ops::RangeInclusive;

use serde_json::{Value, json};

use crate::{
    ModelInfo, Permission, ProviderError, Result, VoiceInfo, speech,
    wire::{error_from_status, list, shorten, text},
};

/// The version is part of each path, because not all of them have the same.
pub const BASE_URL: &str = "https://api.elevenlabs.io/";
pub const MODELS_PATH: &str = "v1/models";
pub const HEAR_PATH: &str = "v1/speech-to-text";
pub const VOICES_PATH: &str = "v2/voices?page_size=100&include_total_count=false";
/// Says what a request was billed.
pub const BILLED: &str = "character-cost";

/// A model that speaks.
pub struct SpeakingModel {
    pub id: &'static str,
    /// The languages of Sky-Dev that it knows. ElevenLabs does not refuse the
    /// others: it says them badly, and nobody is told.
    pub languages: &'static [&'static str],
    /// What one letter costs.
    pub credits: f64,
}

/// The models that speak, the preferred one first: Turbo begins to speak
/// first and costs half. Flash and Multilingual v2 are left out, because they
/// do not know Kannada.
/// <https://elevenlabs.io/docs/overview/models>
pub const SPEAKING: &[SpeakingModel] = &[
    SpeakingModel {
        id: "eleven_v4_turbo",
        languages: &["en", "hi", "kn"],
        credits: 0.5,
    },
    SpeakingModel {
        id: "eleven_v4",
        languages: &["en", "hi", "kn"],
        credits: 1.0,
    },
    SpeakingModel {
        id: "eleven_v3",
        languages: &["en", "hi", "kn"],
        credits: 1.0,
    },
];

/// The models that turn recorded speech into text, the best one first.
const HEARING: &[(&str, &str)] = &[("scribe_v3", "Scribe v3"), ("scribe_v2", "Scribe v2")];

// List prices without tax, read on 26 December 2026. They are the same on all
// plans. <https://elevenlabs.io/pricing/api>
/// Eight cents buy a thousand letters of v4, which are a thousand credits.
const DOLLARS_A_CREDIT: f64 = 0.000_08;
const DOLLARS_AN_HOUR_HEARD: f64 = 0.20;

/// Two bytes a sample, 16,000 samples a second.
const BYTES_A_SECOND: f64 = 32_000.0;
/// How the sound in a WAV file has to be described for ElevenLabs to take it
/// without the file around it: uncompressed, one channel, 16,000 samples a
/// second, 32,000 bytes a second, 2 bytes and 16 bits a sample.
const RAW_SOUND: [u8; 16] = [1, 0, 1, 0, 0x80, 0x3E, 0, 0, 0, 0x7D, 0, 0, 2, 0, 16, 0];

const LONGEST_VOICE_ID: usize = 64;
const LONGEST_ABOUT: usize = 80;

/// The ID becomes a part of the address, so nothing else may be in it.
pub fn voice_id(id: &str) -> Result<&str> {
    let id = id.trim();
    if (1..=LONGEST_VOICE_ID).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(id)
    } else {
        Err(ProviderError::NoSuchVoice)
    }
}

pub fn speak_path(voice: &str) -> Result<String> {
    let voice = voice_id(voice)?;
    // At this rate every plan gets plain samples.
    Ok(format!(
        "v1/text-to-speech/{voice}/stream?output_format=pcm_24000"
    ))
}

/// How fast a voice can speak, compared to its usual speed.
const SPEEDS: RangeInclusive<f32> = 0.7..=1.2;

/// `speed` is 1.0 for the usual one. Then the voice keeps everything that is set in the
/// account.
pub fn speak_body(model: &SpeakingModel, language: &str, text: &str, speed: f32) -> Value {
    let mut body = json!({ "text": text, "model_id": model.id, "language_code": language });
    if (speed - 1.0).abs() > 0.01 {
        // In hundredths, or it would be sent as 0.800000011920929.
        let speed =
            f64::from((speed.clamp(*SPEEDS.start(), *SPEEDS.end()) * 100.0).round()) / 100.0;
        body["voice_settings"] = json!({ "speed": speed });
    }
    body
}

/// v3 and v4 take what is in square brackets as directions, such as
/// `[whispers]`, and do not say it.
pub fn without_directions(text: &str) -> String {
    let said: String = text.chars().filter(|c| !['[', ']'].contains(c)).collect();
    said.trim().to_owned()
}

/// Whether another model may be able to do what this one could not.
pub fn refuses_model(error: &ProviderError, model: &SpeakingModel) -> bool {
    match error {
        ProviderError::NoSuchModel => true,
        // The reasons are not all documented. One that names the model is
        // about the model.
        ProviderError::Rejected(reason) => reason.contains(model.id),
        _ => false,
    }
}

/// Pages and messages come with the same status as sound does.
pub fn is_sound(content_type: Option<&str>) -> bool {
    !content_type.is_some_and(|kind| kind.starts_with("text/") || kind.contains("json"))
}

/// The credits in the header [`BILLED`].
pub fn billed(header: Option<&str>) -> Option<f64> {
    let credits: f64 = header?.trim().parse().ok()?;
    (credits.is_finite() && credits >= 0.0).then_some(credits)
}

/// What speaking costs, in dollars. Some voices of others cost extra, which
/// only what was billed includes.
pub fn speaking_cost(billed: Option<f64>, model: &SpeakingModel, text: &str) -> f64 {
    billed.unwrap_or_else(|| text.chars().count() as f64 * model.credits) * DOLLARS_A_CREDIT
}

/// Puts samples together. A piece may end in the middle of one.
#[derive(Default)]
pub struct Samples {
    half: Option<u8>,
}

impl Samples {
    pub fn join(&mut self, bytes: &[u8]) -> Vec<i16> {
        let bytes: Vec<u8> = self
            .half
            .take()
            .into_iter()
            .chain(bytes.iter().copied())
            .collect();
        let (pairs, rest) = bytes.as_chunks::<2>();
        self.half = rest.first().copied();
        pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect()
    }
}

pub fn hear_form(model: &str, language: Option<&str>, wav: &[u8]) -> speech::Form {
    let raw = raw(wav);
    let mut fields = vec![
        ("model_id", model),
        // Taken without the file around it, sound is understood sooner.
        (
            "file_format",
            if raw.is_some() {
                "pcm_s16le_16"
            } else {
                "other"
            },
        ),
        // Otherwise a cough becomes "(coughs)", and is taken for a request.
        ("tag_audio_events", "false"),
        // Leaves out "um" and what was begun twice.
        ("no_verbatim", "true"),
        ("timestamps_granularity", "none"),
    ];
    fields.extend(language.map(|language| ("language_code", language)));
    match raw {
        Some(raw) => speech::form(&fields, "speech.pcm", "application/octet-stream", raw),
        None => speech::form(&fields, "speech.wav", "audio/wav", wav),
    }
}

/// What turning speech into text cost, in dollars. Silence costs the same.
pub fn hearing_cost(reply: &Value, wav: &[u8]) -> Option<f64> {
    let seconds = reply["audio_duration_secs"]
        .as_f64()
        .or_else(|| Some(raw(wav)?.len() as f64 / BYTES_A_SECOND))?;
    Some(seconds / 3600.0 * DOLLARS_AN_HOUR_HEARD)
}

/// The samples in a WAV file, if they are of the kind that ElevenLabs takes
/// without the file around them. sky-voice records nothing else.
fn raw(wav: &[u8]) -> Option<&[u8]> {
    // The four bytes in between say how long the file is.
    let mut rest = wav.strip_prefix(b"RIFF")?.get(4..)?.strip_prefix(b"WAVE")?;
    let mut fits = false;
    loop {
        let (name, after) = rest.split_first_chunk::<4>()?;
        let (size, after) = after.split_first_chunk::<4>()?;
        let size = u32::from_le_bytes(*size) as usize;
        match name {
            b"fmt " => fits = after.starts_with(&RAW_SOUND),
            b"data" => {
                // A recording that was cut off is still worth hearing.
                let sound = &after[..size.min(after.len())];
                return fits.then(|| &sound[..sound.len() / 2 * 2]);
            }
            _ => {}
        }
        // Every part begins at an even place.
        rest = after.get(size.checked_add(size % 2)?..)?;
    }
}

/// The models that Sky-Dev uses, to speak and to hear.
pub fn models() -> Vec<ModelInfo> {
    let speaking = SPEAKING.iter().map(|model| {
        let name = model.id.replace('_', " ");
        info(model.id, &capital(&name))
    });
    speaking.chain(hearing_models()).collect()
}

/// The models that turn speech into text. ElevenLabs does not list them.
pub fn hearing_models() -> Vec<ModelInfo> {
    HEARING.iter().map(|(id, name)| info(id, name)).collect()
}

/// The best one of them.
#[must_use]
pub fn best_hearing_model() -> ModelInfo {
    let (id, name) = HEARING[0];
    info(id, name)
}

fn info(id: &str, name: &str) -> ModelInfo {
    ModelInfo {
        id: id.to_owned(),
        name: name.to_owned(),
        vision: Some(false),
        tools: Some(false),
        audio: Some(HEARING.iter().any(|(hears, _)| *hears == id)),
        // Not by the token. Each reply is counted when it arrives.
        price: None,
    }
}

pub fn voices(body: &Value) -> Vec<VoiceInfo> {
    list(body, "/voices")
        .iter()
        .filter_map(|voice| {
            let id = voice_id(text(voice, "/voice_id")).ok()?;
            Some(VoiceInfo {
                id: id.to_owned(),
                name: voice_name(voice).unwrap_or_else(|| id.to_owned()),
                about: about(voice),
            })
        })
        .collect()
}

pub fn voice_name(voice: &Value) -> Option<String> {
    let name = text(voice, "/name").trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// What the next page of voices is asked for with.
pub fn next_page(body: &Value) -> Option<&str> {
    let more = body["has_more"].as_bool() == Some(true);
    let token = text(body, "/next_page_token");
    (more && !token.is_empty()).then_some(token)
}

/// Such as "Warm, Indian, female". Whoever made a voice may have left out any
/// of it.
fn about(voice: &Value) -> String {
    let label = |name: &str| {
        text(voice, &format!("/labels/{name}"))
            .trim()
            .replace('_', " ")
    };
    // Newer voices have the first one, older voices the second.
    let character = Some(label("descriptive"))
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| label("description"));
    let labels = [character, capital(&label("accent")), label("gender")];
    let labels: Vec<_> = labels
        .into_iter()
        .filter(|label| !label.is_empty())
        .collect();
    let about = if labels.is_empty() {
        text(voice, "/description").trim().to_owned()
    } else {
        labels.join(", ")
    };
    shorten(capital(&about), LONGEST_ABOUT)
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// The documentation names the errors in `code`. What arrives often has the
/// better name in `status`, which is older, and the number can be any: a key
/// without a permission gives 401, a voice that costs money 402.
/// <https://elevenlabs.io/docs/eleven-api/resources/errors>
pub fn error(status: u16, body: &Value, path: &str) -> ProviderError {
    let detail = &body["detail"];
    let (code, older) = (text(detail, "/code"), text(detail, "/status"));
    let is = |names: &[&str]| names.contains(&code) || names.contains(&older);
    let message = message(detail);

    if is(&["detected_unusual_activity"]) || message.to_lowercase().contains("unusual activity") {
        ProviderError::Blocked
    } else if is(&["missing_permissions", "insufficient_permissions"]) {
        ProviderError::KeyMayNot(permission(path))
    } else if code.contains("model") || older.contains("model") || is_about_model(detail) {
        ProviderError::NoSuchModel
    } else if is(&[
        "paid_plan_required",
        "subscription_required",
        "feature_not_available",
        "free_users_not_allowed",
    ]) {
        ProviderError::NeedsPaidPlan
    } else if is(&["insufficient_credits", "quota_exceeded"]) {
        ProviderError::NoCredit
    } else if is(&[
        "voice_not_found",
        "invalid_voice_id",
        "voice_access_denied",
        "invalid_uid",
    ]) {
        ProviderError::NoSuchVoice
    } else if is(&[
        "rate_limit_exceeded",
        "concurrent_limit_exceeded",
        "too_many_concurrent_requests",
    ]) {
        ProviderError::RateLimited { wait: None }
    } else if is(&["system_busy", "service_unavailable", "maintenance"]) {
        ProviderError::Overloaded
    } else if is(&[
        "text_too_long",
        "max_character_limit_exceeded",
        "audio_too_long",
        "request_too_large",
    ]) {
        ProviderError::TooLarge
    } else if is(&[
        "invalid_api_key",
        "missing_api_key",
        "invalid_authorization_header",
        "needs_authorization",
    ]) || (code == "unauthorized" && ["", code].contains(&older))
    {
        ProviderError::BadKey
    } else if (400..500).contains(&status)
        && ![408, 413, 429].contains(&status)
        && !message.is_empty()
    {
        // Anything else is told as it is, and never taken for a wrong key.
        ProviderError::Rejected(message.to_owned())
    } else {
        error_from_status(status, message)
    }
}

/// There are three forms: with names, as a list of what is wrong with the
/// request, and as a plain text.
fn message(detail: &Value) -> &str {
    match detail {
        Value::String(message) => message,
        Value::Array(_) => text(detail, "/0/msg"),
        _ => text(detail, "/message"),
    }
}

fn is_about_model(detail: &Value) -> bool {
    text(detail, "/param") == "model_id"
        || list(detail, "")
            .iter()
            .any(|wrong| list(wrong, "/loc").contains(&json!("model_id")))
}

/// What a key needs for a request.
fn permission(path: &str) -> Permission {
    if path.contains("text-to-speech") {
        Permission::Speak
    } else if path.contains("speech-to-text") {
        Permission::Hear
    } else {
        Permission::Voices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_speed_changes_the_settings_of_a_voice() {
        let model = &SPEAKING[0];
        let usual = speak_body(model, "en", "Hello", 1.0);
        assert_eq!(usual.get("voice_settings"), None);
        for (wanted, sent) in [(0.8, 0.8), (1.2, 1.2), (3.0, 1.2), (0.1, 0.7)] {
            let body = speak_body(model, "en", "Hello", wanted);
            assert_eq!(body["voice_settings"], json!({ "speed": sent }));
        }
    }

    #[test]
    fn every_model_that_speaks_knows_every_language() {
        for model in SPEAKING {
            for language in ["en", "hi", "kn"] {
                assert!(
                    model.languages.contains(&language),
                    "{} {language}",
                    model.id
                );
            }
            // These answer too, and say Kannada badly.
            for deaf in ["flash", "turbo_v2", "multilingual"] {
                assert!(!model.id.contains(deaf), "{}", model.id);
            }
        }
        assert_eq!(SPEAKING[0].id, "eleven_v4_turbo");
    }

    #[test]
    fn only_letters_and_digits_get_into_the_address() {
        assert_eq!(
            speak_path(" K9wMnqOxfnDmtKBIH8oT\n").unwrap(),
            "v1/text-to-speech/K9wMnqOxfnDmtKBIH8oT/stream?output_format=pcm_24000"
        );
        let long = "a".repeat(65);
        for id in [
            "", "  ", "a/b", "../user", "a?b=c", "a%2Fb", "a b", "ಕ", &*long,
        ] {
            assert_eq!(speak_path(id), Err(ProviderError::NoSuchVoice), "{id}");
        }
    }

    #[test]
    fn stage_directions_are_not_given() {
        for (text, said) in [
            ("[whispers] Press [Enter].", "whispers Press Enter."),
            ("ನಮಸ್ಕಾರ", "ನಮಸ್ಕಾರ"),
            ("[]", ""),
        ] {
            assert_eq!(without_directions(text), said);
        }
    }

    #[test]
    fn samples_survive_any_cut() {
        let expected = [1_i16, -2, 300, i16::MIN, i16::MAX];
        let bytes: Vec<u8> = expected.iter().flat_map(|s| s.to_le_bytes()).collect();
        for size in 1..=bytes.len() {
            let mut samples = Samples::default();
            let joined: Vec<i16> = bytes
                .chunks(size)
                .flat_map(|piece| samples.join(piece))
                .collect();
            assert_eq!(joined, expected, "in pieces of {size}");
        }
        assert!(Samples::default().join(&[]).is_empty());
    }

    #[test]
    fn what_was_billed_counts_before_what_was_said() {
        assert_eq!(billed(Some("70")), Some(70.0));
        assert_eq!(billed(Some(" 1.5 ")), Some(1.5));
        for nothing in [None, Some(""), Some("NaN"), Some("inf"), Some("-1")] {
            assert_eq!(billed(nothing), None, "{nothing:?}");
        }
        let cost = |billed, model| (speaking_cost(billed, model, "ನಮಸ್ಕಾರ") * 1e9).round();
        // Seven signs. The better model costs twice as much.
        assert_eq!(cost(None, &SPEAKING[0]), 280_000.0);
        assert_eq!(cost(None, &SPEAKING[1]), 560_000.0);
        assert_eq!(cost(Some(1000.0), &SPEAKING[0]), 80_000_000.0);
    }

    fn wav(format: &[u8], sound: &[u8]) -> Vec<u8> {
        let mut file = b"RIFF\0\0\0\0WAVE".to_vec();
        for (name, content) in [(b"fmt ", format), (b"LIST", b"odd"), (b"data", sound)] {
            file.extend(name);
            file.extend((content.len() as u32).to_le_bytes());
            file.extend(content);
            if content.len() % 2 == 1 {
                file.push(0);
            }
        }
        file
    }

    #[test]
    fn sound_is_taken_out_of_its_file() {
        assert_eq!(
            raw(&wav(&RAW_SOUND, &[1, 2, 3, 4])),
            Some(&[1, 2, 3, 4][..])
        );
        // Half a sample at the end is of no use.
        assert_eq!(raw(&wav(&RAW_SOUND, &[1, 2, 3])), Some(&[1, 2][..]));
        let mut stereo = RAW_SOUND;
        stereo[2] = 2;
        for other in [wav(&stereo, &[1, 2]), b"RIFF".to_vec(), Vec::new()] {
            assert_eq!(raw(&other), None);
        }
    }

    #[test]
    fn hearing_costs_by_the_second() {
        let nanodollars = |cost: Option<f64>| cost.map(|cost| (cost * 1e9).round());
        let second = wav(&RAW_SOUND, &[0; 32_000]);
        assert_eq!(
            nanodollars(hearing_cost(&json!({}), &second)),
            Some(55_556.0)
        );
        // What ElevenLabs measured counts.
        let reply = json!({ "audio_duration_secs": 3600 });
        assert_eq!(
            nanodollars(hearing_cost(&reply, &second)),
            Some(200_000_000.0)
        );
        assert_eq!(hearing_cost(&json!({}), b"a file of another kind"), None);
    }

    #[test]
    fn voices_are_described_in_a_few_words() {
        for (voice, expected) in [
            (
                json!({ "labels": { "descriptive": "warm", "accent": "indian", "gender": "female" } }),
                "Warm, Indian, female",
            ),
            (
                json!({ "labels": { "description": "middle_aged", "gender": "male" } }),
                "Middle aged, male",
            ),
            (
                json!({ "labels": {}, "description": "a calm voice" }),
                "A calm voice",
            ),
            (json!({ "labels": {}, "description": null }), ""),
        ] {
            assert_eq!(about(&voice), expected);
        }
    }

    #[test]
    fn errors_are_told_apart_by_their_names() {
        use ProviderError::*;
        let named = |code: &str, status: &str| json!({ "detail": { "code": code, "status": status, "message": "m" } });
        let speak = "/v1/text-to-speech/abc/stream";
        for (number, body, path, expected) in [
            (401, named("unauthorized", "invalid_api_key"), speak, BadKey),
            (
                401,
                named("unauthorized", "needs_authorization"),
                speak,
                BadKey,
            ),
            (401, named("unauthorized", ""), speak, BadKey),
            (401, Value::Null, speak, BadKey),
            // Not the key's fault, whatever the number says.
            (
                401,
                named("unauthorized", "detected_unusual_activity"),
                speak,
                Blocked,
            ),
            (
                401,
                named("unauthorized", "something_new"),
                speak,
                Rejected("m".into()),
            ),
            (401, named("", "quota_exceeded"), speak, NoCredit),
            (
                401,
                named("", "missing_permissions"),
                speak,
                KeyMayNot(Permission::Speak),
            ),
            (
                403,
                named("insufficient_permissions", ""),
                "/v1/speech-to-text",
                KeyMayNot(Permission::Hear),
            ),
            (
                401,
                named("", "missing_permissions"),
                "/v2/voices",
                KeyMayNot(Permission::Voices),
            ),
            (402, named("insufficient_credits", ""), speak, NoCredit),
            (
                402,
                named("paid_plan_required", "payment_required"),
                speak,
                NeedsPaidPlan,
            ),
            (
                400,
                named("", "free_users_not_allowed"),
                speak,
                NeedsPaidPlan,
            ),
            (404, named("voice_not_found", ""), speak, NoSuchVoice),
            (400, named("", "voice_not_found"), speak, NoSuchVoice),
            (403, named("voice_access_denied", ""), speak, NoSuchVoice),
            (
                429,
                named("concurrent_limit_exceeded", ""),
                speak,
                RateLimited { wait: None },
            ),
            (429, named("system_busy", ""), speak, Overloaded),
            (429, Value::Null, speak, RateLimited { wait: None }),
            (503, named("maintenance", ""), speak, Overloaded),
            (400, named("text_too_long", ""), speak, TooLarge),
            (400, named("unsupported_model", ""), speak, NoSuchModel),
            (403, named("model_access_denied", ""), speak, NoSuchModel),
            (
                400,
                json!({ "detail": { "code": "invalid_parameters", "param": "model_id" } }),
                speak,
                NoSuchModel,
            ),
            (
                422,
                json!({ "detail": [{ "loc": ["body", "model_id"], "msg": "m" }] }),
                speak,
                NoSuchModel,
            ),
            (
                422,
                json!({ "detail": [{ "loc": ["body", "text"], "msg": "too odd" }] }),
                speak,
                Rejected("too odd".into()),
            ),
            (
                404,
                json!({ "detail": "Not Found" }),
                speak,
                Rejected("Not Found".into()),
            ),
            (500, json!("broken"), speak, Overloaded),
        ] {
            assert_eq!(error(number, &body, path), expected, "{number} {body}");
        }
        assert_eq!(
            error(
                401,
                &json!({ "detail": { "message": "Unusual activity detected. Free Tier usage disabled." } }),
                speak
            ),
            Blocked
        );
    }

    #[test]
    fn only_a_refused_model_is_replaced() {
        let model = &SPEAKING[0];
        let rejected = |reason: &str| ProviderError::Rejected(reason.to_owned());
        assert!(refuses_model(&ProviderError::NoSuchModel, model));
        assert!(refuses_model(
            &rejected("eleven_v4_turbo cannot be used here"),
            model
        ));
        assert!(!refuses_model(&rejected("The text is odd"), model));
        assert!(!refuses_model(&ProviderError::NoSuchVoice, model));
    }
}
