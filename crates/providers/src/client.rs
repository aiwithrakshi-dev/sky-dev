use std::{
    net::IpAddr,
    sync::atomic::{AtomicUsize, Ordering},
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
    Request, Result, Spoken, Transcriber, Transcript, Turn, Usage, VoiceInfo,
    anthropic::{self, MessageDecoder},
    chat::{self, ChatDecoder},
    elevenlabs,
    live::{self, Live},
    openai::{self, ResponseDecoder},
    speech,
    sse::EventSplitter,
    types::Timing,
    wire::{Decoder, shorten, text},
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
/// Someone is waiting for a voice. It begins within a second, and if it
/// stops for this long, it does not go on.
const VOICE_SILENCE: Duration = Duration::from_secs(20);
/// A hundred voices each. Nobody looks through more than a thousand.
const VOICE_PAGES: usize = 10;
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
    /// Which of ElevenLabs' models speaks, once that is known. Not every
    /// account can use the first one.
    speaker: AtomicUsize,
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
            ProviderId::ElevenLabs => elevenlabs::BASE_URL,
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
            speaker: AtomicUsize::new(0),
        })
    }

    /// Lists the models, which also proves that the address and key work.
    pub async fn models(&self, cancel: &CancellationToken) -> Result<Vec<ModelInfo>> {
        or_cancelled(cancel, async {
            type Read = fn(&Value) -> Vec<ModelInfo>;
            let (path, read): (&str, Read) = match self.provider {
                ProviderId::Anthropic => (anthropic::MODELS_PATH, anthropic::models),
                ProviderId::OpenRouter => {
                    self.send(chat::OPENROUTER_KEY_PATH, Content::Nothing)
                        .await?;
                    ("models", chat::models)
                }
                ProviderId::ElevenLabs => return self.elevenlabs_models().await,
                ProviderId::OpenAi => ("models", openai::models),
                ProviderId::Compatible => ("models", chat::models),
            };
            let body = match self.get(path).await {
                // The server is there, but this is not where its models are.
                Err(ProviderError::NoSuchModel) => return Err(ProviderError::Unreadable),
                other => other?,
            };
            if !body["data"].is_array() {
                return Err(ProviderError::Unreadable);
            }
            Ok(read(&body))
        })
        .await
    }

    /// The models are always the same ones. Asking for them proves the key.
    async fn elevenlabs_models(&self) -> Result<Vec<ModelInfo>> {
        match self.get(elevenlabs::MODELS_PATH).await {
            Ok(body) if body.is_array() => Ok(elevenlabs::models()),
            Ok(_) => Err(ProviderError::Unreadable),
            // A key that may only speak is a good key, and is refused in
            // another way than a wrong one.
            Err(ProviderError::KeyMayNot(_)) => Ok(elevenlabs::models()),
            Err(error) => Err(error),
        }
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
                    let body = self.get(speech::OPENROUTER_MODELS_PATH).await?;
                    if !body["data"].is_array() {
                        return Err(ProviderError::Unreadable);
                    }
                    Ok(speech::openrouter_models(&body))
                })
                .await
            }
            // Its list only has the models that speak.
            ProviderId::ElevenLabs => Ok(elevenlabs::hearing_models()),
            // A server of the user's own does not say what its models are for.
            ProviderId::Compatible => self.models(cancel).await,
        }
    }

    /// The voices in the user's account. Only for ElevenLabs.
    pub async fn voices(&self, cancel: &CancellationToken) -> Result<Vec<VoiceInfo>> {
        self.only_elevenlabs()?;
        or_cancelled(cancel, async {
            let mut voices = Vec::new();
            let mut address = elevenlabs::VOICES_PATH.to_owned();
            for _ in 0..VOICE_PAGES {
                let body = self.get(&address).await?;
                if !body["voices"].is_array() {
                    return Err(ProviderError::Unreadable);
                }
                voices.extend(elevenlabs::voices(&body));
                let Some(next) = elevenlabs::next_page(&body) else {
                    break;
                };
                let mut url = self.address(elevenlabs::VOICES_PATH)?;
                url.query_pairs_mut().append_pair("next_page_token", next);
                address = url.into();
            }
            Ok(voices)
        })
        .await
    }

    /// What a voice is called. `None` if the key may not know, although it
    /// may be allowed to speak with the voice. Only for ElevenLabs.
    pub async fn voice_name(
        &self,
        voice: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<String>> {
        self.only_elevenlabs()?;
        let path = format!("v1/voices/{}", elevenlabs::voice_id(voice)?);
        match or_cancelled(cancel, self.get(&path)).await {
            Ok(body) => Ok(elevenlabs::voice_name(&body)),
            Err(ProviderError::KeyMayNot(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Opens a connection that turns speech into text while it is spoken. Nothing of it is
    /// sent yet. Only for ElevenLabs.
    ///
    /// # Errors
    ///
    /// If there is no connection within a few seconds. A proxy of the system is not used for
    /// this. [`transcribe`](Transcriber::transcribe) works then all the same.
    pub async fn listen_live(&self, language: &str) -> Result<Live> {
        self.only_elevenlabs()?;
        live::connect(&self.base, &self.headers, language).await
    }

    /// Says a text in `language`, which is "en", "hi" or "kn". The text has to
    /// be in that language already. `on_sound` gets the samples as they
    /// arrive, one channel at 24 kHz. After an error, it may have got the
    /// beginning. If `cancel` comes after that, it is no error, because the text
    /// has to be paid for all the same. Only for ElevenLabs.
    ///
    /// Keep the client: it remembers which model the account can use. `speed` is 1.0 for the
    /// usual one.
    pub async fn speak(
        &self,
        voice: &str,
        language: &str,
        text: &str,
        speed: f32,
        on_sound: &mut (dyn FnMut(Vec<i16>) + Send),
        cancel: &CancellationToken,
    ) -> Result<Spoken> {
        self.only_elevenlabs()?;
        let path = elevenlabs::speak_path(voice)?;
        let text = elevenlabs::without_directions(text);
        let body = |model: &elevenlabs::SpeakingModel| {
            elevenlabs::speak_body(model, language, &text, speed)
        };
        self.say(&path, language, &text, body, on_sound, cancel)
            .await
    }

    /// Goes through the models until one speaks.
    async fn say(
        &self,
        path: &str,
        language: &str,
        text: &str,
        body: impl Fn(&elevenlabs::SpeakingModel) -> Value,
        on_sound: &mut (dyn FnMut(Vec<i16>) + Send),
        cancel: &CancellationToken,
    ) -> Result<Spoken> {
        let known = self.speaker.load(Ordering::Relaxed);
        for (place, model) in elevenlabs::SPEAKING.iter().enumerate().skip(known) {
            if !model.languages.contains(&language) {
                continue;
            }
            if text.is_empty() {
                return Ok(Spoken {
                    model: model.id,
                    characters: Some(0),
                    usage: Usage {
                        reported_cost: Some(0.0),
                        ..Usage::default()
                    },
                    timing: Timing::default(),
                });
            }
            let start = Instant::now();
            let body = body(model);
            let sent = before_silence(self.send(path, Content::Json(&body)));
            match or_cancelled(cancel, sent).await {
                Ok(response) => {
                    self.speaker.store(place, Ordering::Relaxed);
                    return play(response, model, text, start, on_sound, cancel).await;
                }
                Err(error) if elevenlabs::refuses_model(&error, model) => {
                    tracing::warn!(model = model.id, %error, "trying the next model that speaks");
                }
                Err(error) => return Err(error),
            }
        }
        // The account may have changed. Next time, all of them get a chance.
        self.speaker.store(0, Ordering::Relaxed);
        Err(ProviderError::NoVoice(NO_SPEAKER.to_owned()))
    }

    /// No other provider has voices that Sky-Dev uses.
    fn only_elevenlabs(&self) -> Result<()> {
        if self.provider == ProviderId::ElevenLabs {
            Ok(())
        } else {
            Err(ProviderError::NoVoice(NO_VOICES.to_owned()))
        }
    }

    async fn hear(&self, model: &str, language: Option<&str>, wav: &[u8]) -> Result<Transcript> {
        let start = Instant::now();
        let response = match self.provider {
            ProviderId::Anthropic => return Err(ProviderError::NoSpeech),
            ProviderId::OpenRouter => {
                let body = speech::openrouter_body(model, language, wav);
                self.send(speech::PATH, Content::Json(&body)).await
            }
            ProviderId::OpenAi | ProviderId::Compatible => {
                let form = speech::openai_form(self.provider, model, language, wav);
                self.send(speech::PATH, Content::Form(&form)).await
            }
            ProviderId::ElevenLabs => {
                let form = elevenlabs::hear_form(model, language, wav);
                self.send(elevenlabs::HEAR_PATH, Content::Form(&form)).await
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
        let (text, mut usage) = speech::transcript(&body)?;
        if self.provider == ProviderId::ElevenLabs {
            usage.reported_cost = elevenlabs::hearing_cost(&body, wav);
        }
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
            // None of its models can do this.
            ProviderId::ElevenLabs => return Err(ProviderError::NoSuchModel),
        };

        let start = Instant::now();
        let mut response = self.send(path, Content::Json(&body)).await?;
        let mut first = None;
        let mut splitter = EventSplitter::default();
        let mut complete = false;
        // Not sent again from here on: the user may have seen part of it.
        while !complete && let Some(bytes) = response.chunk().await.map_err(cut_off)? {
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

    /// Asks for something that comes as JSON.
    async fn get(&self, path: &str) -> Result<Value> {
        let response = self.send(path, Content::Nothing).await?;
        response.json().await.map_err(|_| ProviderError::Unreadable)
    }

    fn address(&self, path: &str) -> Result<Url> {
        self.base
            .join(path)
            .map_err(|_| ProviderError::BadAddress(BAD_ADDRESS))
    }

    /// Sends a request, again if that can help, until it is accepted.
    async fn send(&self, path: &str, content: Content<'_>) -> Result<Response> {
        let url = self.address(path)?;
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

        let path = response.url().path().to_owned();
        // Proxies and local servers may answer with something else.
        let body = response.json().await.unwrap_or(Value::Null);
        let error = match self.provider {
            ProviderId::Anthropic => anthropic::error(status, &body),
            ProviderId::OpenAi => openai::error(status, &body),
            ProviderId::OpenRouter | ProviderId::Compatible => chat::error(status, &body),
            ProviderId::ElevenLabs => elevenlabs::error(status, &body, &path),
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
        ProviderError::Rejected(shorten(reason, LONGEST_REASON))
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
        language: Option<&str>,
        wav: &[u8],
        cancel: &CancellationToken,
    ) -> Result<Transcript> {
        let patience = if self.local {
            LOCAL_SPEECH_TIME
        } else {
            SPEECH_TIME
        };
        or_cancelled(cancel, async {
            timeout(patience, self.hear(model, language, wav))
                .await
                .unwrap_or(Err(ProviderError::TimedOut))
        })
        .await
    }
}

const NO_VOICES: &str =
    "Only ElevenLabs has voices for Sky-Dev. Add its key in Settings, under Name & voice.";
const NO_SPEAKER: &str = "Your ElevenLabs account cannot use any of the models that speak this language. Look at your plan on ElevenLabs' website, or choose your computer's voice in Settings, under Name & voice.";

/// Hands on what is said while it arrives, until nobody wants to hear it.
async fn play(
    mut response: Response,
    model: &elevenlabs::SpeakingModel,
    text: &str,
    start: Instant,
    on_sound: &mut (dyn FnMut(Vec<i16>) + Send),
    cancel: &CancellationToken,
) -> Result<Spoken> {
    let header = |name: &str| response.headers().get(name)?.to_str().ok();
    if !elevenlabs::is_sound(header(CONTENT_TYPE.as_str())) {
        return Err(ProviderError::Unreadable);
    }
    let billed = elevenlabs::billed(header(elevenlabs::BILLED));

    let mut first = None;
    let mut samples = elevenlabs::Samples::default();
    // Not sent again from here on: the user may have heard part of it.
    loop {
        let next = before_silence(async { response.chunk().await.map_err(cut_off) });
        let bytes = match or_cancelled(cancel, next).await {
            Ok(Some(bytes)) => bytes,
            Err(ProviderError::Cancelled) if first.is_some() => break,
            Ok(None) => break,
            Err(error) => return Err(error),
        };
        let sound = samples.join(&bytes);
        if !sound.is_empty() {
            first.get_or_insert_with(|| start.elapsed());
            on_sound(sound);
        }
    }
    Ok(Spoken {
        model: model.id,
        characters: billed.map(|credits| credits.round() as u64),
        usage: Usage {
            reported_cost: Some(elevenlabs::speaking_cost(billed, model, text)),
            ..Usage::default()
        },
        timing: Timing {
            // Without any sound, nothing was said.
            first: first.ok_or(ProviderError::Unreadable)?,
            total: start.elapsed(),
        },
    })
}

async fn before_silence<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    timeout(VOICE_SILENCE, work)
        .await
        .unwrap_or(Err(ProviderError::TimedOut))
}

/// Why a reply ends too soon.
fn cut_off(error: reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::TimedOut
    } else {
        ProviderError::Interrupted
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
    match provider {
        ProviderId::Anthropic => {
            headers.insert("x-api-key", secret(key.expose_secret())?);
        }
        ProviderId::ElevenLabs => {
            headers.insert("xi-api-key", secret(key.expose_secret())?);
        }
        ProviderId::OpenAi | ProviderId::OpenRouter | ProviderId::Compatible => {
            let value = format!("Bearer {}", key.expose_secret());
            headers.insert(AUTHORIZATION, secret(&value)?);
        }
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
