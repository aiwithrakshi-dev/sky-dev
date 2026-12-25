use std::{
    net::IpAddr,
    time::{Duration, Instant},
};

use reqwest::{
    Response, Url,
    header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue, RETRY_AFTER},
    redirect::Policy,
};
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use crate::{
    Decider, Decision, Input, ModelInfo, Planner, ProviderError, ProviderId, Question, Reply,
    Request, Result, Transcriber, Transcript, Turn,
    anthropic::{self, MessageDecoder},
    chat::{self, ChatDecoder},
    openai::{self, ResponseDecoder},
    speech,
    sse::EventSplitter,
    types::Timing,
    wire::{Decoder, text},
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest silence between two pieces of a reply.
const SILENCE: Duration = Duration::from_secs(120);
/// A local server may first have to load the model from disk.
const LOCAL_SILENCE: Duration = Duration::from_secs(600);
const RETRIES: u32 = 2;
const FIRST_WAIT: Duration = Duration::from_millis(500);
/// If the provider asks for more than this, the user should know.
const LONGEST_WAIT: Duration = Duration::from_secs(20);
/// Someone is waiting to be understood. A sentence takes a second or two.
const SPEECH_TIME: Duration = Duration::from_secs(45);
/// A server of the user's own may first have to load the model from disk.
const LOCAL_SPEECH_TIME: Duration = Duration::from_secs(120);
/// Enough to think briefly before a one-word answer.
const DECISION_TOKENS: u32 = 2000;
const LONGEST_REASON: usize = 200;

/// A connection to one provider.
pub struct Client {
    provider: ProviderId,
    http: reqwest::Client,
    base: Url,
    /// On this computer or in the same private network.
    local: bool,
    headers: HeaderMap,
    key: Option<SecretString>,
}

/// What goes along with a request.
#[derive(Clone, Copy)]
enum Content<'a> {
    Nothing,
    Json(&'a Value),
    Form(&'a speech::Form),
}

impl Client {
    /// `address` is only needed for the user's own server.
    pub fn new(
        provider: ProviderId,
        key: Option<SecretString>,
        address: Option<&str>,
    ) -> Result<Self> {
        let default = match provider {
            ProviderId::Anthropic => anthropic::BASE_URL,
            ProviderId::OpenAi => openai::BASE_URL,
            ProviderId::OpenRouter => chat::OPENROUTER_URL,
            ProviderId::Compatible => "",
        };
        let base = parse_address(address.unwrap_or(default))?;

        let local = is_local(&base);
        let mut http = reqwest::Client::builder()
            .user_agent(concat!("Sky-Dev/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(if local { LOCAL_SILENCE } else { SILENCE })
            // A redirect could send the key to another site.
            .redirect(Policy::none());
        if local {
            http = http.no_proxy();
        }
        Ok(Self {
            provider,
            http: http.build().map_err(|error| {
                tracing::error!(%error, "could not set up secure connections");
                ProviderError::Unreachable
            })?,
            base,
            local,
            headers: headers(provider, key.as_ref())?,
            key,
        })
    }

    /// Lists the models, which also proves that the address and key work.
    pub async fn models(&self, cancel: &CancellationToken) -> Result<Vec<ModelInfo>> {
        or_cancelled(cancel, async {
            let path = match self.provider {
                ProviderId::Anthropic => anthropic::MODELS_PATH,
                ProviderId::OpenRouter => {
                    self.send(chat::OPENROUTER_KEY_PATH, Content::Nothing)
                        .await?;
                    "models"
                }
                ProviderId::OpenAi | ProviderId::Compatible => "models",
            };
            let response = match self.send(path, Content::Nothing).await {
                // The server is there, but this is not where its models are.
                Err(ProviderError::NoSuchModel) => return Err(ProviderError::Unreadable),
                other => other?,
            };
            let body: Value = response
                .json()
                .await
                .map_err(|_| ProviderError::Unreadable)?;
            if !body["data"].is_array() {
                return Err(ProviderError::Unreadable);
            }
            Ok(match self.provider {
                ProviderId::Anthropic => anthropic::models(&body),
                ProviderId::OpenAi => openai::models(&body),
                ProviderId::OpenRouter | ProviderId::Compatible => chat::models(&body),
            })
        })
        .await
    }

    /// Lists the models that turn speech into text. A provider without any
    /// gives an empty list.
    pub async fn speech_models(&self, cancel: &CancellationToken) -> Result<Vec<ModelInfo>> {
        match self.provider {
            // Its API takes text and pictures, and no sound.
            ProviderId::Anthropic => Ok(Vec::new()),
            ProviderId::OpenAi => {
                let mut models = self.models(cancel).await?;
                models.retain(|model| speech::hears(&model.id));
                Ok(models)
            }
            ProviderId::OpenRouter => {
                or_cancelled(cancel, async {
                    let body: Value = self
                        .send(speech::OPENROUTER_MODELS_PATH, Content::Nothing)
                        .await?
                        .json()
                        .await
                        .map_err(|_| ProviderError::Unreadable)?;
                    if !body["data"].is_array() {
                        return Err(ProviderError::Unreadable);
                    }
                    Ok(speech::openrouter_models(&body))
                })
                .await
            }
            // A server of the user's own does not say what its models are for.
            ProviderId::Compatible => self.models(cancel).await,
        }
    }

    async fn hear(&self, model: &str, wav: &[u8]) -> Result<Transcript> {
        let start = Instant::now();
        let response = match self.provider {
            ProviderId::Anthropic => return Err(ProviderError::NoSpeech),
            ProviderId::OpenRouter => {
                let body = speech::openrouter_body(model, wav);
                self.send(speech::PATH, Content::Json(&body)).await
            }
            ProviderId::OpenAi | ProviderId::Compatible => {
                let form = speech::form(model, wav);
                self.send(speech::PATH, Content::Form(&form)).await
            }
        };
        let response = match response {
            // Servers that only chat have nothing at this address.
            Err(ProviderError::NoSuchModel) if self.provider == ProviderId::Compatible => {
                return Err(ProviderError::NoSpeech);
            }
            other => other?,
        };
        let first = start.elapsed();
        let body: Value = response.json().await.map_err(|error| {
            if error.is_timeout() {
                ProviderError::TimedOut
            } else {
                ProviderError::Unreadable
            }
        })?;
        let (text, usage) = speech::transcript(&body)?;
        Ok(Transcript {
            text,
            usage,
            timing: Timing {
                first,
                total: start.elapsed(),
            },
        })
    }

    async fn reply(
        &self,
        request: &Request,
        on_text: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<Reply> {
        let (path, body, mut decoder): (_, _, Box<dyn Decoder>) = match self.provider {
            ProviderId::Anthropic => (
                anthropic::REPLY_PATH,
                anthropic::body(request),
                Box::new(MessageDecoder::default()),
            ),
            ProviderId::OpenAi => (
                openai::REPLY_PATH,
                openai::body(request),
                Box::new(ResponseDecoder::default()),
            ),
            ProviderId::OpenRouter | ProviderId::Compatible => (
                chat::REPLY_PATH,
                chat::body(self.provider, request),
                Box::new(ChatDecoder::new(self.provider)),
            ),
        };

        let start = Instant::now();
        let mut response = self.send(path, Content::Json(&body)).await?;
        let mut first = None;
        let mut splitter = EventSplitter::default();
        let mut complete = false;
        // Not sent again from here on: the user may have seen part of it.
        while !complete
            && let Some(bytes) = response.chunk().await.map_err(|error| {
                if error.is_timeout() {
                    ProviderError::TimedOut
                } else {
                    ProviderError::Interrupted
                }
            })?
        {
            first.get_or_insert_with(|| start.elapsed());
            for data in splitter.push(&bytes) {
                if data == "[DONE]" {
                    complete = true;
                    break;
                }
                let data = serde_json::from_str(&data).map_err(|_| ProviderError::Unreadable)?;
                complete = decoder
                    .event(&data, on_text)
                    .map_err(|error| self.tidy(error))?;
                if complete {
                    break;
                }
            }
        }

        let mut reply = decoder.finish()?;
        let total = start.elapsed();
        reply.timing = Timing {
            first: first.unwrap_or(total),
            total,
        };
        Ok(reply)
    }

    /// Sends a request, again if that can help, until it is accepted.
    async fn send(&self, path: &str, content: Content<'_>) -> Result<Response> {
        let url = self
            .base
            .join(path)
            .map_err(|_| ProviderError::BadAddress(BAD_ADDRESS))?;
        let mut attempt = 0;
        loop {
            let request = match content {
                Content::Nothing => self.http.get(url.clone()),
                Content::Json(body) => self.http.post(url.clone()).json(body),
                Content::Form(form) => self
                    .http
                    .post(url.clone())
                    .header(CONTENT_TYPE, &form.content_type)
                    .body(form.body.clone()),
            };
            let (error, may_retry) = match request.headers(self.headers.clone()).send().await {
                Ok(response) if response.status().is_success() => return Ok(response),
                Ok(response) => self.read_error(response).await,
                // A local server that is not running will not start by itself.
                Err(error) if error.is_connect() => (
                    ProviderError::Unreachable,
                    self.provider != ProviderId::Compatible,
                ),
                // The provider may be working on it, and would charge twice.
                Err(error) if error.is_timeout() => (ProviderError::TimedOut, false),
                Err(_) => (ProviderError::Interrupted, false),
            };

            let wait = match error {
                ProviderError::RateLimited { wait: Some(wait) } => wait,
                _ => FIRST_WAIT * 2_u32.pow(attempt),
            };
            if !may_retry || !error.is_temporary() || attempt == RETRIES || wait > LONGEST_WAIT {
                return Err(error);
            }
            tracing::warn!(provider = self.provider.name(), %error, ?wait, "trying again");
            sleep(wait).await;
            attempt += 1;
        }
    }

    /// What went wrong, and whether the provider allows trying again.
    async fn read_error(&self, response: Response) -> (ProviderError, bool) {
        let status = response.status().as_u16();
        let header = |name: &str| response.headers().get(name)?.to_str().ok();
        let may_retry = header("x-should-retry") != Some("false");
        let wait = header(RETRY_AFTER.as_str())
            .and_then(|seconds| seconds.parse().ok())
            .map(Duration::from_secs);

        // Proxies and local servers may answer with something else.
        let body = response.json().await.unwrap_or(Value::Null);
        let error = match self.provider {
            ProviderId::Anthropic => anthropic::error(status, &body),
            ProviderId::OpenAi => openai::error(status, &body),
            ProviderId::OpenRouter | ProviderId::Compatible => chat::error(status, &body),
        };
        let error = match error {
            ProviderError::RateLimited { .. } => ProviderError::RateLimited { wait },
            other => self.tidy(other),
        };
        (error, may_retry)
    }

    /// Providers repeat keys in their messages, and some messages are long.
    fn tidy(&self, error: ProviderError) -> ProviderError {
        let ProviderError::Rejected(mut reason) = error else {
            return error;
        };
        if let Some(key) = &self.key {
            reason = reason.replace(key.expose_secret(), "[key]");
        }
        if let Some((end, _)) = reason.char_indices().nth(LONGEST_REASON) {
            reason.truncate(end);
            reason.push('…');
        }
        ProviderError::Rejected(reason)
    }
}

#[async_trait::async_trait]
impl Planner for Client {
    async fn plan(
        &self,
        request: &Request,
        on_text: &(dyn for<'t> Fn(&'t str) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<Reply> {
        or_cancelled(cancel, self.reply(request, on_text)).await
    }
}

#[async_trait::async_trait]
impl Decider for Client {
    async fn decide(
        &self,
        model: &str,
        question: &Question,
        cancel: &CancellationToken,
    ) -> Result<Decision> {
        let request = Request {
            model: model.to_owned(),
            system: question.instructions.clone(),
            turns: vec![Turn::User(vec![Input::Text(question.facts.clone())])],
            answer_schema: Some(json!({
                "type": "object",
                "properties": { "answer": { "type": "string", "enum": question.answers } },
                "required": ["answer"],
                "additionalProperties": false,
            })),
            max_tokens: DECISION_TOKENS,
            ..Request::default()
        };
        let reply = or_cancelled(cancel, self.reply(&request, &|_| {})).await?;
        // Not every local server keeps to the schema.
        let body: Value =
            serde_json::from_str(reply.text.trim()).map_err(|_| ProviderError::Unreadable)?;
        let answer = question
            .answers
            .iter()
            .find(|answer| **answer == text(&body, "/answer"))
            .copied()
            .ok_or(ProviderError::Unreadable)?;
        Ok(Decision {
            answer,
            usage: reply.usage,
            timing: reply.timing,
        })
    }
}

#[async_trait::async_trait]
impl Transcriber for Client {
    async fn transcribe(
        &self,
        model: &str,
        wav: &[u8],
        cancel: &CancellationToken,
    ) -> Result<Transcript> {
        let patience = if self.local {
            LOCAL_SPEECH_TIME
        } else {
            SPEECH_TIME
        };
        or_cancelled(cancel, async {
            timeout(patience, self.hear(model, wav))
                .await
                .unwrap_or(Err(ProviderError::TimedOut))
        })
        .await
    }
}

/// Dropping the work closes its connection.
async fn or_cancelled<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(ProviderError::Cancelled),
        result = work => result,
    }
}

fn headers(provider: ProviderId, key: Option<&SecretString>) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    if provider == ProviderId::Anthropic {
        headers.insert(
            "anthropic-version",
            HeaderValue::from_static(anthropic::VERSION),
        );
    }
    let Some(key) = key else {
        return Ok(headers);
    };
    let secret = |text: &str| {
        let mut value = HeaderValue::from_str(text).map_err(|_| ProviderError::BadKey)?;
        // Keeps it out of debug output.
        value.set_sensitive(true);
        Ok(value)
    };
    if provider == ProviderId::Anthropic {
        headers.insert("x-api-key", secret(key.expose_secret())?);
    } else {
        let value = format!("Bearer {}", key.expose_secret());
        headers.insert(AUTHORIZATION, secret(&value)?);
    }
    Ok(headers)
}

const BAD_ADDRESS: &str =
    "That is not a web address Sky-Dev can use. It should look like http://localhost:11434/v1.";

fn parse_address(address: &str) -> Result<Url> {
    let bad = |_| ProviderError::BadAddress(BAD_ADDRESS);
    let address = address.trim().trim_end_matches('/');
    let address = if address.contains("://") {
        format!("{address}/")
    } else {
        format!("http://{address}/")
    };
    let url = Url::parse(&address).map_err(bad)?;
    if !["http", "https"].contains(&url.scheme())
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ProviderError::BadAddress(BAD_ADDRESS));
    }
    if url.scheme() == "http" && !is_local(&url) {
        return Err(ProviderError::BadAddress(
            "Your screen and key would travel unprotected to that address. Use https:// for a server outside your own network.",
        ));
    }
    Ok(url)
}

/// On this computer or in the same private network.
fn is_local(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    match host.trim_matches(['[', ']']).parse() {
        Ok(IpAddr::V4(address)) => {
            address.is_loopback() || address.is_private() || address.is_link_local()
        }
        Ok(IpAddr::V6(address)) => address.is_loopback() || address.is_unique_local(),
        Err(_) => host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usable_addresses_are_accepted() {
        for (address, expected) in [
            ("http://localhost:11434/v1", "http://localhost:11434/v1/"),
            (" localhost:1234/v1/ ", "http://localhost:1234/v1/"),
            ("http://127.0.0.1:8000/v1", "http://127.0.0.1:8000/v1/"),
            ("http://[::1]:8000/v1", "http://[::1]:8000/v1/"),
            (
                "http://192.168.1.20:1234/v1",
                "http://192.168.1.20:1234/v1/",
            ),
            ("https://llm.example.com/v1", "https://llm.example.com/v1/"),
        ] {
            assert_eq!(parse_address(address).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn unsafe_and_broken_addresses_are_refused() {
        for address in [
            "",
            "http://",
            "ftp://localhost/v1",
            "file:///etc/passwd",
            "http://user:secret@localhost/v1",
            "http://localhost/v1?key=secret",
            // Not on the user's own network, so these need https.
            "http://example.com/v1",
            "http://8.8.8.8/v1",
            "http://localhost.example.com/v1",
            "http://172.32.0.1/v1",
        ] {
            assert!(
                matches!(parse_address(address), Err(ProviderError::BadAddress(_))),
                "{address}"
            );
        }
    }
}
