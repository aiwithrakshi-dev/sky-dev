//! Runs the real client against a server on this computer that gives prepared
//! answers. See `fixtures/README.md` for where the answers come from.

// A crash is how a test fails.
#![allow(clippy::unwrap_used)]

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use sky_providers::{
    CancellationToken, Client, Decider, Input, ModelInfo, Permission, Planner, ProviderError,
    ProviderId, Question, Reply, Request, Spoken, Stop, Tool, ToolResult, Transcriber, Turn, Usage,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const KEY: &str = "sk-test-CANARY";

const ANTHROPIC_CALL: &str = include_str!("fixtures/documented/anthropic-tool-call.sse");
const OPENAI_CALL: &str = include_str!("fixtures/documented/openai-tool-call.sse");
const OPENROUTER_CALL: &str = include_str!("fixtures/documented/openrouter-tool-call.sse");
const OPENROUTER_MODELS: &str = include_str!("fixtures/live/openrouter-models.json");
const ANTHROPIC_BAD_KEY: &str = include_str!("fixtures/live/anthropic-bad-key.json");
const OPENAI_BAD_KEY: &str = include_str!("fixtures/live/openai-bad-key.json");
const OPENROUTER_BAD_KEY: &str = include_str!("fixtures/live/openrouter-bad-key.json");
const OPENROUTER_SPEECH_MODELS: &str = include_str!("fixtures/live/openrouter-speech-models.json");
const OPENAI_TRANSCRIPTION: &str = include_str!("fixtures/documented/openai-transcription.json");
const OPENROUTER_TRANSCRIPTION: &str =
    include_str!("fixtures/documented/openrouter-transcription.json");
const ELEVENLABS_BAD_KEY: &str = include_str!("fixtures/live/elevenlabs-bad-key.json");
const ELEVENLABS_VOICES: &str = include_str!("fixtures/documented/elevenlabs-voices.json");
const ELEVENLABS_TRANSCRIPTION: &str =
    include_str!("fixtures/documented/elevenlabs-transcription.json");

/// One prepared answer.
struct Answer {
    status: u16,
    headers: &'static str,
    body: Vec<u8>,
    /// Keep the connection open and say nothing more.
    hang: bool,
}

fn answer(status: u16, body: impl Into<Vec<u8>>) -> Answer {
    Answer {
        status,
        headers: "",
        body: body.into(),
        hang: false,
    }
}

struct Received {
    head: String,
    /// `Null` when it is not JSON.
    body: Value,
    raw: Vec<u8>,
}

struct Server {
    address: String,
    received: Arc<Mutex<Vec<Received>>>,
}

impl Server {
    /// Gives each answer once, in order.
    async fn start(answers: Vec<Answer>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let received = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&received);
        tokio::spawn(async move {
            for answer in answers {
                let (mut connection, _) = listener.accept().await.unwrap();
                let request = read(&mut connection).await;
                log.lock().unwrap().push(request);
                let length = if answer.hang || answer.headers.contains("Transfer-Encoding") {
                    String::new()
                } else {
                    format!("Content-Length: {}\r\n", answer.body.len())
                };
                let head = format!(
                    "HTTP/1.1 {} Test\r\nConnection: close\r\n{length}{}\r\n",
                    answer.status, answer.headers
                );
                connection.write_all(head.as_bytes()).await.unwrap();
                connection.write_all(&answer.body).await.unwrap();
                if answer.hang {
                    // Until the client hangs up.
                    let _ = connection.read(&mut [0]).await;
                }
            }
        });
        Self { address, received }
    }

    fn client(&self, provider: ProviderId) -> Client {
        Client::new(provider, Some(KEY.into()), Some(&self.address)).unwrap()
    }

    /// ElevenLabs has the version in each path and not in its address.
    fn elevenlabs(&self) -> Client {
        let address = self.address.trim_end_matches("/v1");
        Client::new(ProviderId::ElevenLabs, Some(KEY.into()), Some(address)).unwrap()
    }

    fn requests(&self) -> usize {
        self.received.lock().unwrap().len()
    }

    fn body(&self, index: usize) -> Value {
        self.received.lock().unwrap()[index].body.clone()
    }

    fn head(&self, index: usize) -> String {
        self.received.lock().unwrap()[index].head.clone()
    }

    fn raw(&self, index: usize) -> Vec<u8> {
        self.received.lock().unwrap()[index].raw.clone()
    }
}

async fn read(connection: &mut TcpStream) -> Received {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let count = connection.read(&mut buffer).await.unwrap();
        bytes.extend_from_slice(&buffer[..count]);
        // Sound is not text, so the end of the head is looked for in bytes.
        let complete = bytes
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .and_then(|end| {
                let head = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                let length = head
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .map_or(0, |length| length.parse().unwrap());
                let raw = &bytes[end + 4..];
                (raw.len() >= length).then(|| Received {
                    body: serde_json::from_slice(raw).unwrap_or(Value::Null),
                    raw: raw.to_vec(),
                    head,
                })
            });
        if let Some(received) = complete {
            return received;
        }
        assert_ne!(count, 0, "the request was cut off");
    }
}

fn request() -> Request {
    Request {
        model: "a-model".into(),
        system: "Be brief.".into(),
        turns: vec![Turn::User(vec![
            Input::Text("What is the weather?".into()),
            Input::Jpeg(vec![1, 2, 3]),
        ])],
        tools: vec![Tool {
            name: "get_weather",
            description: "Gets the weather",
            schema: json!({
                "type": "object",
                "properties": { "location": { "type": "string" } },
                "required": ["location"],
            }),
        }],
        answer_schema: None,
        max_tokens: 1000,
    }
}

async fn plan(client: &Client, request: &Request) -> Result<(Reply, String), ProviderError> {
    let text = Mutex::new(String::new());
    let reply = client
        .plan(
            request,
            &|piece| text.lock().unwrap().push_str(piece),
            &CancellationToken::new(),
        )
        .await?;
    Ok((reply, text.into_inner().unwrap()))
}

#[tokio::test]
async fn a_tool_call_is_understood_in_every_format() {
    for (provider, stream, location, text) in [
        (
            ProviderId::Anthropic,
            ANTHROPIC_CALL,
            "San Francisco, CA",
            "Okay, let's check the weather for San Francisco, CA:",
        ),
        (
            ProviderId::OpenAi,
            OPENAI_CALL,
            "Paris, France",
            "Checking.",
        ),
        (
            ProviderId::OpenRouter,
            OPENROUTER_CALL,
            "Paris",
            "Checking.",
        ),
        (
            ProviderId::Compatible,
            OPENROUTER_CALL,
            "Paris",
            "Checking.",
        ),
    ] {
        let server = Server::start(vec![answer(200, stream)]).await;
        let (reply, streamed) = plan(&server.client(provider), &request()).await.unwrap();
        assert_eq!(reply.stop, Stop::CallsTools, "{provider:?}");
        assert_eq!(reply.text, text, "{provider:?}");
        assert_eq!(streamed, text, "{provider:?}");
        assert_eq!(reply.calls.len(), 1, "{provider:?}");
        assert_eq!(reply.calls[0].name, "get_weather");
        assert_eq!(reply.calls[0].arguments, json!({ "location": location }));
        assert!(reply.usage.output > 0, "{provider:?}");
        assert!(reply.timing.first <= reply.timing.total);
    }
}

#[tokio::test]
async fn usage_does_not_count_cached_tokens_twice() {
    let server = Server::start(vec![answer(200, OPENAI_CALL), answer(200, OPENROUTER_CALL)]).await;
    let (openai, _) = plan(&server.client(ProviderId::OpenAi), &request())
        .await
        .unwrap();
    assert_eq!(openai.usage.input, 376);
    assert_eq!(openai.usage.cached_input, 1024);
    assert_eq!(openai.usage.cache_write, 100);
    assert_eq!(openai.usage.total_input(), 1500);

    let (openrouter, _) = plan(&server.client(ProviderId::OpenRouter), &request())
        .await
        .unwrap();
    assert_eq!(openrouter.usage.input, 8);
    assert_eq!(openrouter.usage.nanodollars(None), Some(1_200_000));
}

#[tokio::test]
async fn requests_have_the_shape_each_provider_documents() {
    let server = Server::start(vec![
        answer(200, ANTHROPIC_CALL),
        answer(200, OPENAI_CALL),
        answer(200, OPENROUTER_CALL),
    ])
    .await;
    for provider in [
        ProviderId::Anthropic,
        ProviderId::OpenAi,
        ProviderId::OpenRouter,
    ] {
        plan(&server.client(provider), &request()).await.unwrap();
    }

    let (head, body) = (server.head(0), server.body(0));
    assert!(head.starts_with("post /v1/messages "));
    assert!(head.contains("anthropic-version: 2026-10-21"));
    assert!(head.contains("x-api-key: sk-test-canary"));
    assert_eq!(body["system"][0]["text"], "Be brief.");
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["messages"][0]["content"][1]["source"]["data"], "AQID");
    assert_eq!(body["tools"][0]["input_schema"]["type"], "object");

    let (head, body) = (server.head(1), server.body(1));
    assert!(head.starts_with("post /v1/responses "));
    assert!(head.contains("authorization: bearer sk-test-canary"));
    assert_eq!(body["instructions"], "Be brief.");
    assert_eq!(body["store"], false);
    assert_eq!(
        body["input"][0]["content"][1]["image_url"],
        "data:image/jpeg;base64,AQID"
    );
    assert_eq!(body["tools"][0]["name"], "get_weather");

    let (head, body) = (server.head(2), server.body(2));
    assert!(head.starts_with("post /v1/chat/completions "));
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(
        body["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/jpeg;base64,AQID"
    );
    assert_eq!(body["tools"][0]["function"]["name"], "get_weather");
}

/// Anthropic takes nothing but text in the result of a call that has failed, and wants all
/// results before anything else.
#[tokio::test]
async fn a_failed_call_has_its_picture_beside_it() {
    let server = Server::start(vec![answer(200, ANTHROPIC_CALL)]).await;
    let client = server.client(ProviderId::Anthropic);
    let mut request = request();
    let result = |call_id: &str, failed| ToolResult {
        call_id: call_id.to_owned(),
        content: vec![Input::Text("Look".into()), Input::Jpeg(vec![1, 2, 3])],
        failed,
    };
    let results = vec![result("one", true), result("two", false)];
    request.turns.push(Turn::ToolResults(results));
    plan(&client, &request).await.unwrap();

    let body = server.body(0);
    let content = body["messages"][1]["content"].as_array().unwrap();
    let kinds: Vec<_> = content.iter().map(|block| &block["type"]).collect();
    assert_eq!(kinds, ["tool_result", "tool_result", "image"]);
    assert_eq!(content[0]["is_error"], true);
    assert_eq!(content[0]["content"].as_array().unwrap().len(), 1);
    assert_eq!(content[1]["content"][1]["type"], "image");
}

/// Newer models check that nothing before their thinking was changed, so everything is kept.
#[tokio::test]
async fn a_conversation_with_thoughts_is_kept_whole() {
    let server = Server::start(vec![
        answer(200, ANTHROPIC_CALL),
        answer(200, ANTHROPIC_CALL),
    ])
    .await;
    let client = server.client(ProviderId::Anthropic);
    let mut request = request();
    let (mut reply, _) = plan(&client, &request).await.unwrap();
    assert!(!reply.needs_its_history());
    let thought = json!({ "type": "thinking", "thinking": "", "signature": "abc" });
    reply.original.as_array_mut().unwrap().insert(0, thought);
    assert!(reply.needs_its_history());
    request.turns.push(Turn::Model(reply.clone()));
    plan(&client, &request).await.unwrap();
    let body = server.body(1);
    assert_eq!(body["cache_control"]["type"], "ephemeral");
    assert_eq!(body["messages"][1]["content"], reply.original);
}

/// A conversation continues with the original reply, thinking included.
#[tokio::test]
async fn replies_are_sent_back_unchanged() {
    for (provider, stream, pointer) in [
        (ProviderId::Anthropic, ANTHROPIC_CALL, "/messages"),
        (ProviderId::OpenAi, OPENAI_CALL, "/input"),
        (ProviderId::OpenRouter, OPENROUTER_CALL, "/messages"),
    ] {
        let server = Server::start(vec![answer(200, stream), answer(200, stream)]).await;
        let client = server.client(provider);
        let mut request = request();
        let (reply, _) = plan(&client, &request).await.unwrap();
        let result = ToolResult {
            call_id: reply.calls[0].id.clone(),
            content: vec![Input::Text("Sunny".into()), Input::Jpeg(vec![1, 2, 3])],
            failed: false,
        };
        request.turns.push(Turn::Model(reply.clone()));
        request.turns.push(Turn::ToolResults(vec![result]));
        plan(&client, &request).await.unwrap();

        let body = server.body(1);
        let sent = body.pointer(pointer).unwrap().to_string();
        assert!(sent.contains("Sunny"), "{provider:?}");
        match provider {
            ProviderId::Anthropic => {
                // It is kept up to here. The picture after it is out of date the next time.
                let mut sent = body["messages"][1]["content"].clone();
                let kept = sent[1].as_object_mut().unwrap().remove("cache_control");
                assert_eq!(kept, Some(json!({ "type": "ephemeral" })));
                assert_eq!(sent, reply.original);
                assert!(!body["messages"][2].to_string().contains("cache_control"));
                assert_eq!(body.get("cache_control"), None);
                assert_eq!(
                    body["messages"][1]["content"][1]["input"]["location"],
                    "San Francisco, CA"
                );
                assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
            }
            ProviderId::OpenAi => {
                assert_eq!(body["input"][1]["encrypted_content"], "gAAAA");
                assert_eq!(body["input"][4]["call_id"], "call_1234xyz");
            }
            _ => {
                let details = &body["messages"][2]["reasoning_details"];
                assert_eq!(details.as_array().unwrap().len(), 1);
                assert_eq!(details[0]["text"], "The user wants weather.");
                assert_eq!(details[0]["signature"], "abc");
                assert_eq!(body["messages"][3]["role"], "tool");
                assert_eq!(body["messages"][4]["role"], "user");
            }
        }
    }
}

/// The user may switch to another provider in the middle of a task.
#[tokio::test]
async fn a_reply_from_another_provider_is_translated() {
    let server = Server::start(vec![
        answer(200, ANTHROPIC_CALL),
        answer(200, OPENAI_CALL),
        answer(200, OPENROUTER_CALL),
        answer(200, ANTHROPIC_CALL),
    ])
    .await;
    let mut request = request();
    let (first, _) = plan(&server.client(ProviderId::Anthropic), &request)
        .await
        .unwrap();
    request.turns.push(Turn::Model(first));
    let (second, _) = plan(&server.client(ProviderId::OpenAi), &request)
        .await
        .unwrap();
    plan(&server.client(ProviderId::OpenRouter), &request)
        .await
        .unwrap();
    request.turns[1] = Turn::Model(second);
    plan(&server.client(ProviderId::Anthropic), &request)
        .await
        .unwrap();

    assert_eq!(server.body(1)["input"][2]["name"], "get_weather");
    let call = &server.body(2)["messages"][2]["tool_calls"][0];
    assert_eq!(call["function"]["name"], "get_weather");
    let block = &server.body(3)["messages"][1]["content"][1];
    assert_eq!(block["input"]["location"], "Paris, France");
    assert!(!server.body(3).to_string().contains("gAAAA"));
}

#[tokio::test]
async fn refused_keys_are_recognised_and_never_repeated() {
    for (provider, status, body) in [
        (ProviderId::Anthropic, 401, ANTHROPIC_BAD_KEY),
        (ProviderId::OpenAi, 401, OPENAI_BAD_KEY),
        (ProviderId::OpenRouter, 401, OPENROUTER_BAD_KEY),
    ] {
        let server = Server::start(vec![answer(status, body)]).await;
        let error = server
            .client(provider)
            .models(&CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(error, ProviderError::BadKey);
        assert_eq!(server.requests(), 1, "a bad key is not tried again");
        assert!(!error.explain(provider).contains("sk-"));
    }

    let echo = json!({ "error": { "message": format!("{KEY} is odd. {}", "x".repeat(999)) } });
    let server = Server::start(vec![answer(400, echo.to_string())]).await;
    let error = plan(&server.client(ProviderId::OpenAi), &request())
        .await
        .unwrap_err();
    let shown = error.explain(ProviderId::OpenAi);
    assert!(shown.contains("[key] is odd"), "{shown}");
    assert!(!format!("{shown}{error:?}").contains(KEY));
    assert!(shown.len() < 400);
}

#[tokio::test]
async fn errors_are_told_apart() {
    let anthropic = |kind: &str, code: &str| {
        json!({ "type": "error", "error": {
            "type": kind, "message": "m", "details": { "error_code": code }
        }})
    };
    let openai = |code: &str| json!({ "error": { "message": "m", "type": "t", "code": code } });
    let openrouter = |code: u16| json!({ "error": { "message": "m", "code": code } });
    use ProviderError::*;
    use ProviderId::*;
    for (provider, status, body, expected) in [
        (Anthropic, 402, anthropic("billing_error", ""), NoCredit),
        (
            Anthropic,
            429,
            anthropic("rate_limit_error", "enforced_spend_limit_reached"),
            NoCredit,
        ),
        (
            Anthropic,
            403,
            anthropic("permission_error", ""),
            NotAllowed,
        ),
        (
            Anthropic,
            404,
            anthropic("not_found_error", ""),
            NoSuchModel,
        ),
        (Anthropic, 413, anthropic("request_too_large", ""), TooLarge),
        (OpenAi, 429, openai("credit_balance_exhausted"), NoCredit),
        (
            OpenAi,
            429,
            openai("project_spend_limit_exceeded"),
            NoCredit,
        ),
        (
            OpenAi,
            429,
            openai("organization_usage_limit_exceeded"),
            NoCredit,
        ),
        (OpenAi, 404, openai("model_not_found"), NoSuchModel),
        (OpenAi, 400, openai("invalid_value"), Rejected("m".into())),
        (OpenRouter, 402, openrouter(402), NoCredit),
        (OpenRouter, 403, openrouter(403), NotAllowed),
        (Compatible, 404, json!("not found"), NoSuchModel),
    ] {
        let server = Server::start(vec![answer(status, body.to_string())]).await;
        let error = plan(&server.client(provider), &request())
            .await
            .unwrap_err();
        assert_eq!(error, expected, "{provider:?} {status} {body}");
    }
}

#[tokio::test]
async fn temporary_errors_are_tried_again() {
    let overloaded = || {
        answer(
            529,
            r#"{"type":"error","error":{"type":"overloaded_error"}}"#,
        )
    };
    let server = Server::start(vec![
        overloaded(),
        overloaded(),
        answer(200, ANTHROPIC_CALL),
    ])
    .await;
    plan(&server.client(ProviderId::Anthropic), &request())
        .await
        .unwrap();
    assert_eq!(server.requests(), 3);

    let server = Server::start(vec![overloaded(), overloaded(), overloaded()]).await;
    let error = plan(&server.client(ProviderId::Anthropic), &request())
        .await
        .unwrap_err();
    assert_eq!(error, ProviderError::Overloaded);
    assert_eq!(server.requests(), 3);
}

#[tokio::test]
async fn the_provider_decides_how_long_to_wait() {
    let limited = |headers| Answer {
        headers,
        ..answer(429, r#"{"error":{"code":"rate_limit_exceeded"}}"#)
    };
    let server = Server::start(vec![
        limited("Retry-After: 1\r\n"),
        answer(200, OPENAI_CALL),
    ])
    .await;
    let start = Instant::now();
    plan(&server.client(ProviderId::OpenAi), &request())
        .await
        .unwrap();
    assert!(start.elapsed() >= Duration::from_secs(1));

    // Too long to wait without telling the user.
    let server = Server::start(vec![limited("Retry-After: 90\r\n")]).await;
    let error = plan(&server.client(ProviderId::OpenAi), &request())
        .await
        .unwrap_err();
    assert!(error.explain(ProviderId::OpenAi).contains("2 minutes"));

    let server = Server::start(vec![limited("X-Should-Retry: false\r\n")]).await;
    plan(&server.client(ProviderId::OpenAi), &request())
        .await
        .unwrap_err();
    assert_eq!(server.requests(), 1);
}

#[tokio::test]
async fn stopping_takes_effect_at_once() {
    let start_of_reply = &ANTHROPIC_CALL[..ANTHROPIC_CALL.find("event: ping").unwrap()];
    for body in ["", start_of_reply] {
        let server = Server::start(vec![Answer {
            hang: true,
            ..answer(200, body)
        }])
        .await;
        let client = server.client(ProviderId::Anthropic);
        let cancel = CancellationToken::new();
        let stopper = cancel.clone();
        let stopped = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            stopper.cancel();
            Instant::now()
        });
        let error = client.plan(&request(), &|_| {}, &cancel).await.unwrap_err();
        let delay = stopped.await.unwrap().elapsed();
        assert_eq!(error, ProviderError::Cancelled);
        assert!(delay < Duration::from_millis(100), "took {delay:?}");
    }
}

#[tokio::test]
async fn half_a_reply_is_never_acted_on() {
    // The connection ends before the reply does.
    for (provider, stream) in [
        (ProviderId::Anthropic, ANTHROPIC_CALL),
        (ProviderId::OpenAi, OPENAI_CALL),
        (ProviderId::OpenRouter, OPENROUTER_CALL),
    ] {
        let half = &stream[..stream.len() / 2];
        let server = Server::start(vec![answer(200, half)]).await;
        let error = plan(&server.client(provider), &request())
            .await
            .unwrap_err();
        assert_eq!(error, ProviderError::Interrupted, "{provider:?}");
    }

    // The model ran out of tokens in the middle of a call.
    for (provider, stream) in [
        (
            ProviderId::Anthropic,
            ANTHROPIC_CALL
                .replace(
                    r#""stop_reason":"tool_use""#,
                    r#""stop_reason":"max_tokens""#,
                )
                .replace(r#" CA\"}"#, ""),
        ),
        (
            ProviderId::OpenRouter,
            OPENROUTER_CALL
                .replace(r#""tool_calls"}"#, r#""length"}"#)
                .replace(r#"\"Paris\"}"#, ""),
        ),
    ] {
        let server = Server::start(vec![answer(200, stream)]).await;
        let (reply, _) = plan(&server.client(provider), &request()).await.unwrap();
        assert_eq!(reply.stop, Stop::TooLong, "{provider:?}");
        assert!(reply.calls.is_empty(), "{provider:?}");
    }
}

#[tokio::test]
async fn errors_in_the_middle_of_a_reply_are_noticed() {
    for (provider, event, expected) in [
        (
            ProviderId::Anthropic,
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            ProviderError::Overloaded,
        ),
        (
            ProviderId::OpenAi,
            r#"{"type":"response.failed","response":{"status":"failed","error":{"code":"server_error","message":"m"}}}"#,
            ProviderError::Overloaded,
        ),
        (
            ProviderId::OpenRouter,
            r#"{"error":{"code":402,"message":"m"},"choices":[{"delta":{},"finish_reason":"error"}]}"#,
            ProviderError::NoCredit,
        ),
    ] {
        let server = Server::start(vec![answer(200, format!("data: {event}\n\n"))]).await;
        let error = plan(&server.client(provider), &request())
            .await
            .unwrap_err();
        assert_eq!(error, expected, "{provider:?}");
    }
}

#[tokio::test]
async fn keys_do_not_follow_a_redirect() {
    let other = Server::start(vec![answer(200, "{}")]).await;
    let headers = format!("Location: {}/models\r\n", other.address);
    let server = Server::start(vec![Answer {
        headers: headers.leak(),
        ..answer(302, "")
    }])
    .await;
    server
        .client(ProviderId::OpenAi)
        .models(&CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(other.requests(), 0);
}

#[tokio::test]
async fn models_are_listed_with_what_the_provider_says_about_them() {
    let server = Server::start(vec![
        answer(200, "{}"),
        answer(200, OPENROUTER_MODELS),
        answer(200, r#"{"object":"list","data":[{"id":"llama3.2"}]}"#),
        answer(
            200,
            r#"{"data":[{"id":"claude-opus-5-6","display_name":"Claude Opus 5.6",
                "capabilities":{"image_input":{"supported":true}}}]}"#,
        ),
        answer(200, r#"{"data":[{"id":"gpt-6-luna"}]}"#),
    ])
    .await;
    let cancel = CancellationToken::new();
    let list = async |provider| server.client(provider).models(&cancel).await.unwrap();

    let models = list(ProviderId::OpenRouter).await;
    // The list is public, so the key is checked separately.
    assert!(server.head(0).starts_with("get /v1/key "));
    let haiku = &models[0];
    assert_eq!(haiku.name, "Anthropic: Claude Haiku 5.5");
    assert_eq!((haiku.vision, haiku.tools), (Some(true), Some(true)));
    let price = haiku.price.unwrap();
    assert_eq!((price.input, price.output), (0.1, 0.5));
    assert_eq!((price.cached_input, price.cache_write), (0.01, 0.125));
    assert!(models.iter().any(|model| model.tools == Some(false)));

    let models = list(ProviderId::Compatible).await;
    assert_eq!(models[0].name, "llama3.2");
    assert_eq!((models[0].vision, models[0].price), (None, None));

    let models = list(ProviderId::Anthropic).await;
    assert_eq!(models[0].name, "Claude Opus 5.6");
    assert_eq!(models[0].vision, Some(true));
    assert_eq!(models[0].price.unwrap().input, 4.0);

    let models = list(ProviderId::OpenAi).await;
    assert_eq!((models[0].vision, models[0].tools), (None, None));
}

#[tokio::test]
async fn a_wrong_address_or_missing_server_is_explained() {
    let server = Server::start(vec![answer(404, "nothing here"), answer(200, "<html>")]).await;
    let client = server.client(ProviderId::Compatible);
    for _ in 0..2 {
        let error = client.models(&CancellationToken::new()).await.unwrap_err();
        assert_eq!(error, ProviderError::Unreadable);
        assert!(error.explain(ProviderId::Compatible).contains("/v1"));
    }

    let nobody = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", nobody.local_addr().unwrap());
    drop(nobody);
    let client = Client::new(ProviderId::Compatible, None, Some(&address)).unwrap();
    let error = client.models(&CancellationToken::new()).await.unwrap_err();
    assert_eq!(error, ProviderError::Unreachable);
}

#[tokio::test]
async fn decisions_accept_only_the_given_answers() {
    let question = Question {
        instructions: "Is this risky?".into(),
        facts: "Click “Delete”".into(),
        answers: vec!["yes", "no"],
    };
    let reply = |text: &str| {
        let piece =
            json!({ "choices": [{ "delta": { "content": text }, "finish_reason": "stop" }] });
        answer(200, format!("data: {piece}\n\ndata: [DONE]\n\n"))
    };
    let server = Server::start(vec![
        reply(r#"{"answer":"yes"}"#),
        reply(r#"{"answer":"maybe"}"#),
        reply("yes"),
    ])
    .await;
    let client = server.client(ProviderId::Compatible);
    let cancel = CancellationToken::new();
    let decision = client.decide("m", &question, &cancel).await.unwrap();
    assert_eq!(decision.answer, "yes");
    let schema = &server.body(0)["response_format"]["json_schema"]["schema"];
    assert_eq!(schema["properties"]["answer"]["enum"], json!(["yes", "no"]));
    for _ in 0..2 {
        let error = client.decide("m", &question, &cancel).await.unwrap_err();
        assert_eq!(error, ProviderError::Unreadable);
    }
}

/// Not a recording, but with every byte that a recording can have in it.
fn sound() -> Vec<u8> {
    let mut wav = b"RIFF".to_vec();
    wav.extend((0..=u8::MAX).cycle().take(40_000));
    wav
}

fn ids(models: &[ModelInfo]) -> Vec<&str> {
    models.iter().map(|model| model.id.as_str()).collect()
}

#[tokio::test]
async fn speech_goes_to_openai_and_your_own_server_as_a_file() {
    for (provider, language, field) in [
        (ProviderId::OpenAi, None, ""),
        // OpenAI's newest model has a name of its own for it.
        (ProviderId::OpenAi, Some("kn"), "languages[]"),
        (ProviderId::Compatible, Some("kn"), "language"),
    ] {
        let server = Server::start(vec![answer(200, OPENAI_TRANSCRIPTION)]).await;
        let wav = sound();
        let heard = server
            .client(provider)
            .transcribe("gpt-transcribe", language, &wav, &CancellationToken::new())
            .await
            .unwrap();
        assert!(heard.text.starts_with("Imagine the wildest idea"));
        assert!(heard.text.ends_with("do that."));
        let expected = Usage {
            input: 14,
            output: 45,
            ..Usage::default()
        };
        assert_eq!(heard.usage, expected);
        assert!(heard.timing.first <= heard.timing.total);

        let head = server.head(0);
        assert!(head.starts_with("post /v1/audio/transcriptions "), "{head}");
        assert!(head.contains("authorization: bearer sk-test-canary"));
        let boundary = head
            .lines()
            .find_map(|line| line.strip_prefix("content-type: multipart/form-data; boundary="))
            .unwrap();
        let raw = server.raw(0);
        let told = language.map_or(String::new(), |language| {
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n\
                 {language}\r\n"
            )
        });
        let before = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n\
             gpt-transcribe\r\n{told}--{boundary}\r\n\
             Content-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\n\
             Content-Type: audio/wav\r\n\r\n"
        );
        let after = format!("\r\n--{boundary}--\r\n");
        assert!(raw.starts_with(before.as_bytes()));
        assert!(raw.ends_with(after.as_bytes()));
        assert!(
            raw[before.len()..raw.len() - after.len()] == wav[..],
            "the sound changed on the way"
        );
    }
}

#[tokio::test]
async fn speech_goes_to_openrouter_inside_json() {
    let server = Server::start(vec![answer(200, OPENROUTER_TRANSCRIPTION)]).await;
    let heard = server
        .client(ProviderId::OpenRouter)
        .transcribe(
            "openai/whisper-1",
            Some("hi"),
            &[1, 2, 3],
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(
        heard.text,
        "Hello, this is a test of OpenAI speech-to-text transcription."
    );
    let expected = Usage {
        input: 83,
        output: 30,
        reported_cost: Some(0.000_508),
        ..Usage::default()
    };
    assert_eq!(heard.usage, expected);
    // What was said stays out of anything that is printed.
    assert!(!format!("{heard:?}").contains("Hello"));

    assert!(server.head(0).starts_with("post /v1/audio/transcriptions "));
    assert_eq!(
        server.body(0),
        json!({
            "model": "openai/whisper-1",
            "language": "hi",
            "input_audio": { "data": "AQID", "format": "wav" },
        })
    );
}

#[tokio::test]
async fn a_provider_without_speech_to_text_says_so() {
    let server = Server::start(vec![answer(404, "404 page not found")]).await;
    let cancel = CancellationToken::new();

    // Anthropic takes no sound, so nothing is sent to it.
    let anthropic = server.client(ProviderId::Anthropic);
    let error = anthropic
        .transcribe("claude-opus-5-6", None, &sound(), &cancel)
        .await
        .unwrap_err();
    assert_eq!(error, ProviderError::NoSpeech);
    assert!(
        error
            .explain(ProviderId::Anthropic)
            .contains("another provider")
    );
    assert!(anthropic.speech_models(&cancel).await.unwrap().is_empty());
    assert_eq!(server.requests(), 0);

    // A server that only chats has nothing at that address.
    let error = server
        .client(ProviderId::Compatible)
        .transcribe("llama3.2", None, &sound(), &cancel)
        .await
        .unwrap_err();
    assert_eq!(error, ProviderError::NoSpeech);
    assert!(
        error
            .explain(ProviderId::Compatible)
            .contains("audio/transcriptions")
    );
}

#[tokio::test]
async fn only_models_that_hear_are_offered_for_speech() {
    let server = Server::start(vec![
        answer(200, OPENROUTER_SPEECH_MODELS),
        answer(
            200,
            r#"{"data":[{"id":"gpt-6-luna"},{"id":"gpt-transcribe"},{"id":"tts-1"},
                {"id":"gpt-4o-transcribe-diarize"},{"id":"whisper-1"}]}"#,
        ),
        answer(
            200,
            r#"{"data":[{"id":"llama3.2"},{"id":"whisper-large-v3"}]}"#,
        ),
    ])
    .await;
    let cancel = CancellationToken::new();
    let list = async |provider| {
        server
            .client(provider)
            .speech_models(&cancel)
            .await
            .unwrap()
    };

    // OpenRouter has a list of its own for them, which needs no key check.
    let models = list(ProviderId::OpenRouter).await;
    assert!(
        server
            .head(0)
            .starts_with("get /v1/audio/transcriptions/models ")
    );
    assert_eq!(
        ids(&models),
        [
            "openai/gpt-transcribe",
            "elevenlabs/scribe-v3",
            "openai/whisper-1"
        ]
    );
    assert_eq!(models[0].name, "OpenAI: GPT Transcribe");
    assert_eq!((models[0].audio, models[0].price), (Some(true), None));

    // OpenAI lists everything together.
    let models = list(ProviderId::OpenAi).await;
    assert!(server.head(1).starts_with("get /v1/models "));
    assert_eq!(ids(&models), ["gpt-transcribe", "whisper-1"]);

    // A server of your own does not say what its models are for.
    let models = list(ProviderId::Compatible).await;
    assert_eq!(ids(&models), ["llama3.2", "whisper-large-v3"]);
}

#[tokio::test]
async fn a_reply_without_the_words_is_an_error() {
    let server = Server::start(vec![
        answer(200, r#"{"transcript":"hello"}"#),
        answer(200, "<html>"),
        answer(401, OPENAI_BAD_KEY),
    ])
    .await;
    let client = server.client(ProviderId::OpenAi);
    let cancel = CancellationToken::new();
    for expected in [
        ProviderError::Unreadable,
        ProviderError::Unreadable,
        ProviderError::BadKey,
    ] {
        let error = client
            .transcribe("whisper-1", None, &sound(), &cancel)
            .await
            .unwrap_err();
        assert_eq!(error, expected);
    }
    assert_eq!(server.requests(), 3);
}

#[tokio::test]
async fn waiting_for_the_words_can_be_stopped() {
    let server = Server::start(vec![Answer {
        hang: true,
        ..answer(200, "")
    }])
    .await;
    let client = server.client(ProviderId::OpenAi);
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    let stopped = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        stopper.cancel();
        Instant::now()
    });
    let error = client
        .transcribe("whisper-1", None, &sound(), &cancel)
        .await
        .unwrap_err();
    let delay = stopped.await.unwrap().elapsed();
    assert_eq!(error, ProviderError::Cancelled);
    assert!(delay < Duration::from_millis(100), "took {delay:?}");
}

const VOICE: &str = "K9wMnqOxfnDmtKBIH8oT";

/// Says it and collects the samples.
async fn speak(client: &Client, text: &str) -> (Result<Spoken, ProviderError>, Vec<i16>) {
    let mut heard = Vec::new();
    let spoken = client
        .speak(
            VOICE,
            "kn",
            text,
            1.0,
            &mut |sound| heard.extend(sound),
            &CancellationToken::new(),
        )
        .await;
    (spoken, heard)
}

/// Samples as they travel.
fn bytes(samples: &[i16]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

fn refusal(code: &str) -> String {
    json!({ "detail": { "code": code, "status": code, "message": "m" } }).to_string()
}

#[tokio::test]
async fn a_text_is_said_in_the_chosen_language() {
    let samples: Vec<i16> = (0..20_000).collect();
    let server = Server::start(vec![
        Answer {
            headers: "Content-Type: audio/pcm\r\nCharacter-Cost: 70\r\n",
            ..answer(200, bytes(&samples))
        },
        answer(200, bytes(&[1, 2])),
    ])
    .await;
    let client = server.elevenlabs();

    let (spoken, heard) = speak(&client, "[calm] ನಮಸ್ಕಾರ").await;
    let spoken = spoken.unwrap();
    assert!(heard == samples, "the sound changed on the way");
    assert_eq!(spoken.model, "eleven_v4_turbo");
    assert_eq!(spoken.characters, Some(70));
    assert_eq!(spoken.usage.nanodollars(None), Some(5_600_000));
    assert_eq!(spoken.usage.total_input(), 0);
    assert!(spoken.timing.first <= spoken.timing.total);

    let head = server.head(0);
    let path = format!("post /v1/text-to-speech/{VOICE}/stream?output_format=pcm_24000 ");
    assert!(head.starts_with(&path.to_lowercase()), "{head}");
    assert!(head.contains("xi-api-key: sk-test-canary"));
    assert!(!head.contains("authorization"));
    assert_eq!(
        server.body(0),
        json!({
            "text": "calm ನಮಸ್ಕಾರ",
            "model_id": "eleven_v4_turbo",
            "language_code": "kn",
        })
    );

    // If it does not say what it billed, the list price counts.
    let (spoken, _) = speak(&client, "ಹಾಯ್").await;
    let spoken = spoken.unwrap();
    assert_eq!(spoken.characters, None);
    assert_eq!(spoken.usage.nanodollars(None), Some(160_000));
}

#[tokio::test]
async fn the_next_model_speaks_if_an_account_cannot_use_the_first() {
    let server = Server::start(vec![
        answer(403, refusal("model_access_denied")),
        answer(200, bytes(&[1])),
        answer(200, bytes(&[2])),
        // Later, the others are refused too.
        answer(400, refusal("unsupported_model")),
        answer(400, refusal("unsupported_model")),
        answer(200, bytes(&[3])),
    ])
    .await;
    let client = server.elevenlabs();
    let model = |index: usize| server.body(index)["model_id"].clone();

    let (spoken, heard) = speak(&client, "ಹಾಯ್").await;
    assert_eq!((spoken.unwrap().model, &*heard), ("eleven_v4", &[1][..]));
    // What worked is asked first from now on.
    let (spoken, _) = speak(&client, "ಹಾಯ್").await;
    assert_eq!(spoken.unwrap().model, "eleven_v4");
    assert_eq!(model(2), "eleven_v4");

    let (error, heard) = speak(&client, "ಹಾಯ್").await;
    let words = error.unwrap_err().explain(ProviderId::ElevenLabs);
    assert!(words.contains("your computer's voice"), "{words}");
    assert!(heard.is_empty());
    assert_eq!(model(4), "eleven_v3");
    // The user may have changed the plan, so all of them are asked again.
    speak(&client, "ಹಾಯ್").await.0.unwrap();
    assert_eq!(model(5), "eleven_v4_turbo");
}

#[tokio::test]
async fn why_nothing_is_said_is_explained() {
    let lacks = json!({ "detail": {
        "status": "missing_permissions",
        "message": "The API key you used is missing the permission text_to_speech to execute this operation.",
    }});
    let paid = json!({ "detail": {
        "type": "payment_required",
        "code": "paid_plan_required",
        "message": "Free users cannot use library voices via the API.",
        "status": "payment_required",
    }});
    let unusual = json!({ "detail": {
        "status": "detected_unusual_activity",
        "message": "Unusual activity detected. Free Tier usage disabled.",
    }});
    for (status, body, expected, words) in [
        (
            401,
            ELEVENLABS_BAD_KEY.to_owned(),
            ProviderError::BadKey,
            "Copy the key",
        ),
        (
            401,
            lacks.to_string(),
            ProviderError::KeyMayNot(Permission::Speak),
            "“Text to Speech”",
        ),
        (
            402,
            paid.to_string(),
            ProviderError::NeedsPaidPlan,
            "paid ElevenLabs plan",
        ),
        (
            402,
            refusal("insufficient_credits"),
            ProviderError::NoCredit,
            "Add credit",
        ),
        (
            404,
            refusal("voice_not_found"),
            ProviderError::NoSuchVoice,
            "voice ID again",
        ),
        (401, unusual.to_string(), ProviderError::Blocked, "VPN"),
        (
            400,
            refusal("something_new"),
            ProviderError::Rejected("m".to_owned()),
            "“m”",
        ),
    ] {
        let server = Server::start(vec![answer(status, body)]).await;
        let (error, heard) = speak(&server.elevenlabs(), "ಹಾಯ್").await;
        let error = error.unwrap_err();
        assert_eq!(error, expected);
        let told = error.explain(ProviderId::ElevenLabs);
        assert!(told.contains(words), "{told}");
        assert!(heard.is_empty());
        assert_eq!(server.requests(), 1, "{expected:?} is not tried again");
    }
}

#[tokio::test]
async fn nothing_is_asked_for_that_cannot_be_said() {
    let server = Server::start(Vec::new()).await;
    let client = server.elevenlabs();
    let cancel = CancellationToken::new();
    let (spoken, heard) = speak(&client, " [] ").await;
    assert_eq!(spoken.unwrap().usage.nanodollars(None), Some(0));
    assert!(heard.is_empty());

    let nobody = &mut |_: Vec<i16>| {};
    let error = client
        .speak("../user", "en", "Hi", 1.0, nobody, &cancel)
        .await;
    assert_eq!(error, Err(ProviderError::NoSuchVoice));
    // A language that no model is known to speak well.
    let error = client.speak(VOICE, "xx", "Hi", 1.0, nobody, &cancel).await;
    assert!(matches!(error, Err(ProviderError::NoVoice(_))));
    // The others have no voices, and ElevenLabs does not think.
    let openai = server.client(ProviderId::OpenAi);
    let error = openai.voices(&cancel).await;
    assert!(matches!(error, Err(ProviderError::NoVoice(_))));
    let error = plan(&client, &request()).await.unwrap_err();
    assert_eq!(error, ProviderError::NoSuchModel);
    assert!(!ProviderId::ElevenLabs.thinks() && ProviderId::OpenAi.thinks());
    assert_eq!(server.requests(), 0);
}

#[tokio::test]
async fn sound_that_breaks_off_is_noticed() {
    let server = Server::start(vec![
        // Promises more than it gives.
        Answer {
            headers: "Transfer-Encoding: chunked\r\n",
            ..answer(200, "4\r\nabcd\r\n")
        },
        answer(200, ""),
        Answer {
            headers: "Content-Type: application/json\r\n",
            ..answer(200, "{}")
        },
    ])
    .await;
    let client = server.elevenlabs();
    let (error, heard) = speak(&client, "ಹಾಯ್").await;
    assert_eq!(error, Err(ProviderError::Interrupted));
    assert_eq!(bytes(&heard), b"abcd");
    for _ in 0..2 {
        let (error, heard) = speak(&client, "ಹಾಯ್").await;
        assert_eq!(error, Err(ProviderError::Unreadable));
        assert!(heard.is_empty());
    }
}

#[tokio::test]
async fn speaking_can_be_stopped_in_the_middle() {
    let server = Server::start(vec![Answer {
        hang: true,
        ..answer(200, bytes(&[1, 2, 3]))
    }])
    .await;
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    let mut heard = Vec::new();
    // Whoever plays the sound may be who stops it.
    let mut on_sound = |sound: Vec<i16>| {
        heard.extend(sound);
        stopper.cancel();
    };
    let start = Instant::now();
    let spoken = server
        .elevenlabs()
        .speak(VOICE, "en", "Hello", 1.0, &mut on_sound, &cancel)
        .await
        .unwrap();
    assert_eq!(heard, [1, 2, 3]);
    assert!(start.elapsed() < Duration::from_secs(5));
    // All of it has to be paid for.
    assert!(spoken.usage.reported_cost > Some(0.0));
}

#[tokio::test]
async fn nothing_is_said_or_paid_if_it_is_stopped_before_the_first_sound() {
    let server = Server::start(vec![Answer {
        hang: true,
        ..answer(200, bytes(&[]))
    }])
    .await;
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        stopper.cancel();
    });
    let mut on_sound = |sound: Vec<i16>| panic!("{sound:?}");
    let error = server
        .elevenlabs()
        .speak(VOICE, "en", "Hello", 1.0, &mut on_sound, &cancel)
        .await;
    assert_eq!(error, Err(ProviderError::Cancelled));
}

#[tokio::test]
async fn a_key_that_may_only_speak_is_a_good_key() {
    let lacks = |permission: &str| {
        let message = format!("The API key you used is missing the permission {permission}.");
        let body = json!({ "detail": { "status": "missing_permissions", "message": message } });
        answer(401, body.to_string())
    };
    let server = Server::start(vec![
        answer(200, r#"[{"model_id":"eleven_v4_turbo"}]"#),
        lacks("models_read"),
        answer(401, ELEVENLABS_BAD_KEY),
        lacks("voices_read"),
        lacks("voices_read"),
    ])
    .await;
    let client = server.elevenlabs();
    let cancel = CancellationToken::new();
    for _ in 0..2 {
        let models = client.models(&cancel).await.unwrap();
        assert_eq!(
            ids(&models),
            [
                "eleven_v4_turbo",
                "eleven_v4",
                "eleven_v3",
                "scribe_v3",
                "scribe_v2"
            ]
        );
        assert_eq!(models[0].name, "Eleven v4 turbo");
    }
    assert!(server.head(0).starts_with("get /v1/models "));
    let error = client.models(&cancel).await.unwrap_err();
    assert_eq!(error, ProviderError::BadKey);

    let error = client.voices(&cancel).await.unwrap_err();
    assert_eq!(error, ProviderError::KeyMayNot(Permission::Voices));
    // Whoever may not know the name can still use the voice.
    assert_eq!(client.voice_name(VOICE, &cancel).await, Ok(None));
}

#[tokio::test]
async fn all_voices_of_an_account_are_listed() {
    let server = Server::start(vec![
        answer(200, ELEVENLABS_VOICES),
        answer(
            200,
            r#"{"voices":[{"voice_id":"second","name":"","labels":{}},
                {"voice_id":"not/an/id","name":"Odd"}],"has_more":false}"#,
        ),
        answer(200, r#"{"voice_id":"second","name":" Asha "}"#),
    ])
    .await;
    let client = server.elevenlabs();
    let cancel = CancellationToken::new();
    let voices = client.voices(&cancel).await.unwrap();
    let voices: Vec<_> = voices
        .iter()
        .map(|voice| (&*voice.id, &*voice.name, &*voice.about))
        .collect();
    assert_eq!(
        voices,
        [
            (
                "21m00Tcm4TlvDq8ikWAM",
                "Rachel",
                "Expressive, American, female"
            ),
            ("second", "second", ""),
        ]
    );
    let first = "get /v2/voices?page_size=100&include_total_count=false ";
    assert!(server.head(0).starts_with(first));
    assert!(
        server
            .head(1)
            .contains("&next_page_token=a+page%26more http")
    );

    let name = client.voice_name("second", &cancel).await.unwrap();
    assert_eq!(name.as_deref(), Some("Asha"));
    assert!(server.head(2).starts_with("get /v1/voices/second "));
}

#[tokio::test]
async fn elevenlabs_hears_one_language() {
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
    // One channel of 16 bits at 16 kHz, uncompressed.
    wav.extend([1, 0, 1, 0, 0x80, 0x3E, 0, 0, 0, 0x7D, 0, 0, 2, 0, 16, 0]);
    wav.extend(b"data\x04\0\0\0\x01\xFF\x02\xFE");
    let server = Server::start(vec![
        answer(200, ELEVENLABS_TRANSCRIPTION),
        answer(200, r#"{"text":""}"#),
        answer(401, refusal("missing_permissions")),
    ])
    .await;
    let client = server.elevenlabs();
    let cancel = CancellationToken::new();
    let models = client.speech_models(&cancel).await.unwrap();
    assert_eq!(ids(&models), ["scribe_v3", "scribe_v2"]);
    assert_eq!(server.requests(), 0);

    let heard = client
        .transcribe("scribe_v3", Some("kn"), &wav, &cancel)
        .await
        .unwrap();
    assert_eq!(heard.text, "Hello world!");
    // 1.8 seconds at 20 cents an hour.
    assert_eq!(heard.usage.nanodollars(None), Some(100_000));
    assert!(server.head(0).starts_with("post /v1/speech-to-text "));
    let raw = server.raw(0);
    let form = String::from_utf8_lossy(&raw);
    for (field, value) in [
        ("model_id", "scribe_v3"),
        ("file_format", "pcm_s16le_16"),
        ("language_code", "kn"),
        ("tag_audio_events", "false"),
        ("no_verbatim", "true"),
        ("timestamps_granularity", "none"),
    ] {
        let part = format!("name=\"{field}\"\r\n\r\n{value}\r\n");
        assert!(form.contains(&part), "{field}");
    }
    // Only the samples are sent, and not the file around them.
    assert!(!form.contains("RIFF"));
    let sound = b"\r\n\r\n\x01\xFF\x02\xFE\r\n--";
    assert!(raw.windows(sound.len()).any(|window| window == sound));

    // Any other file is sent as it is, and the language can be left open.
    let heard = client
        .transcribe("scribe_v2", None, b"another kind", &cancel)
        .await
        .unwrap();
    assert_eq!(heard.text, "");
    assert_eq!(heard.usage.nanodollars(None), None);
    let raw = server.raw(1);
    let form = String::from_utf8_lossy(&raw);
    assert!(form.contains("name=\"file_format\"\r\n\r\nother\r\n"));
    assert!(form.contains("another kind"));
    assert!(!form.contains("language_code"));

    let error = client
        .transcribe("scribe_v3", Some("kn"), &wav, &cancel)
        .await
        .unwrap_err();
    assert_eq!(error, ProviderError::KeyMayNot(Permission::Hear));
}
