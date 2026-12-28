//! Turns speech into text while somebody is still speaking. Only ElevenLabs can do that for
//! all the languages of Sky-Dev.
//! <https://elevenlabs.io/docs/api-reference/speech-to-text/v-1-speech-to-text-realtime>
//!
//! A connection is opened as soon as somebody begins, because that takes a moment, and
//! nothing is sent through it before [`Live::hear`] is called.

use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use futures_util::{SinkExt, StreamExt};
use reqwest::{Url, header::HeaderMap};
use rustls::{ClientConfig, crypto::aws_lc_rs};
use rustls_platform_verifier::BuilderVerifierExt;
use serde_json::{Value, json};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    Connector, MaybeTlsStream, WebSocketStream, connect_async_tls_with_config,
    tungstenite::{self, Message, client::IntoClientRequest},
};

use crate::{
    ProviderError, Result, Transcript, Usage,
    types::Timing,
    wire::{error_from_status, text},
};

/// It knows English, Hindi and Kannada.
/// <https://elevenlabs.io/docs/overview/models#scribe-v3-live>
pub const MODEL: &str = "scribe_v3_live";
const PATH: &str = "v1/speech-to-text/realtime";
/// Samples a second of what is sent: one channel, 16 bits.
const RATE: u32 = 16_000;
/// The list price without tax for one hour of sound, read on 28 December 2026.
/// <https://elevenlabs.io/pricing/api>
const DOLLARS_AN_HOUR: f64 = 0.22;
/// Whoever waits longer than this is quicker with the usual way.
const TIME_TO_CONNECT: Duration = Duration::from_secs(3);
const TIME_TO_ANSWER: Duration = Duration::from_secs(4);
/// A second of sound at most goes into one message.
const LONGEST_PIECE: usize = RATE as usize;

/// An open connection. Dropping it closes it.
pub struct Live {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    /// How many samples were sent.
    sent: usize,
}

/// `language` is "en", "hi" or "kn".
fn address(base: &Url, language: &str) -> Result<Url> {
    let mut url = base.join(PATH).map_err(|_| ProviderError::Unreachable)?;
    let scheme = if base.scheme() == "http" { "ws" } else { "wss" };
    url.set_scheme(scheme)
        .map_err(|()| ProviderError::Unreachable)?;
    url.query_pairs_mut().extend_pairs([
        ("model_id", MODEL),
        ("audio_format", "pcm_16000"),
        ("language_code", language),
        // Sky-Dev knows by itself when somebody has finished.
        ("commit_strategy", "manual"),
        // Leaves out "um" and what was begun twice.
        ("no_verbatim", "true"),
    ]);
    Ok(url)
}

/// Checks certificates the way the system does, like every other request.
fn secure() -> Result<Connector> {
    static CONFIG: OnceLock<Option<Arc<ClientConfig>>> = OnceLock::new();
    let config = CONFIG.get_or_init(|| {
        let made = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .and_then(BuilderVerifierExt::with_platform_verifier);
        match made {
            Ok(config) => Some(Arc::new(config.with_no_client_auth())),
            Err(error) => {
                tracing::error!(%error, "could not set up secure connections");
                None
            }
        }
    });
    let config = config.clone().ok_or(ProviderError::Unreachable)?;
    Ok(Connector::Rustls(config))
}

pub async fn connect(base: &Url, headers: &HeaderMap, language: &str) -> Result<Live> {
    let url = address(base, language)?;
    let mut request = (url.as_str().into_client_request()).map_err(|error| problem(&error))?;
    request.headers_mut().extend(headers.clone());
    // What is sent is waited for, so it must not wait for more.
    let opening = connect_async_tls_with_config(request, None, true, Some(secure()?));
    let (socket, _) = timeout(TIME_TO_CONNECT, opening)
        .await
        .map_err(|_| ProviderError::TimedOut)?
        .map_err(|error| problem(&error))?;
    Ok(Live { socket, sent: 0 })
}

/// The reason inside may quote the request, so nothing of it is kept.
fn problem(error: &tungstenite::Error) -> ProviderError {
    match error {
        tungstenite::Error::Http(response) => error_from_status(response.status().as_u16(), ""),
        tungstenite::Error::Io(_) | tungstenite::Error::Tls(_) => ProviderError::Unreachable,
        _ => ProviderError::Interrupted,
    }
}

impl Live {
    /// Sends the next piece of what somebody is saying: one channel at 16 kHz.
    ///
    /// # Errors
    ///
    /// If the connection is gone.
    pub async fn hear(&mut self, samples: &[i16]) -> Result<()> {
        for piece in samples.chunks(LONGEST_PIECE) {
            self.send(piece, false).await?;
            self.sent += piece.len();
        }
        Ok(())
    }

    /// They have finished. Returns all that they have said.
    ///
    /// # Errors
    ///
    /// If there is no text within a few seconds.
    pub async fn finish(mut self) -> Result<Transcript> {
        let start = Instant::now();
        self.send(&[], true).await?;
        let said = timeout(TIME_TO_ANSWER, self.text())
            .await
            .unwrap_or(Err(ProviderError::TimedOut))?;
        let total = start.elapsed();
        // Nobody waits for the goodbye.
        drop(self.socket);
        let seconds = self.sent as f64 / f64::from(RATE);
        Ok(Transcript {
            text: said,
            usage: Usage {
                reported_cost: Some(seconds / 3600.0 * DOLLARS_AN_HOUR),
                ..Usage::default()
            },
            timing: Timing {
                first: total,
                total,
            },
        })
    }

    async fn send(&mut self, samples: &[i16], ends: bool) -> Result<()> {
        let bytes: Vec<u8> = samples.iter().flat_map(|it| it.to_le_bytes()).collect();
        let message = json!({
            "message_type": "input_audio_chunk",
            "audio_base_64": BASE64_STANDARD.encode(bytes),
            "commit": ends,
            "sample_rate": RATE,
        });
        let sent = self.socket.send(Message::text(message.to_string())).await;
        sent.map_err(|error| problem(&error))
    }

    /// Waits for the text that does not change any more.
    async fn text(&mut self) -> Result<String> {
        while let Some(message) = self.socket.next().await {
            let message = match message.map_err(|error| problem(&error))? {
                Message::Text(message) => message,
                Message::Close(_) => break,
                _ => continue,
            };
            let body: Value =
                serde_json::from_str(&message).map_err(|_| ProviderError::Unreadable)?;
            match text(&body, "/message_type") {
                "committed_transcript" => return Ok(text(&body, "/text").trim().to_owned()),
                kind => {
                    if let Some(error) = refusal(kind) {
                        return Err(error);
                    }
                }
            }
        }
        Err(ProviderError::Interrupted)
    }
}

/// What kind of trouble a message is about. `None` if it is about none.
fn refusal(kind: &str) -> Option<ProviderError> {
    Some(match kind {
        "auth_error" => ProviderError::BadKey,
        "quota_exceeded" => ProviderError::NoCredit,
        "rate_limited" | "commit_throttled" => ProviderError::RateLimited { wait: None },
        "queue_overflow" | "resource_exhausted" => ProviderError::Overloaded,
        "unaccepted_terms" => ProviderError::NotAllowed,
        "transcriber_error"
        | "input_error"
        | "invalid_request"
        | "error"
        | "session_time_limit_exceeded"
        | "chunk_size_exceeded"
        | "insufficient_audio_activity" => ProviderError::Unreadable,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use tokio::net::TcpListener;
    use tokio_tungstenite::{accept_hdr_async, tungstenite::handshake::server};

    use super::*;

    /// Listens to one connection. Answers with these messages once somebody has finished, and
    /// returns the address it was asked for, the key, and how many samples came.
    async fn server(
        answers: Vec<Value>,
    ) -> (Url, tokio::task::JoinHandle<(String, String, usize)>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let heard = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (mut path, mut key) = (String::new(), String::new());
            #[allow(clippy::result_large_err)]
            let look = |request: &server::Request, response: server::Response| {
                path = request.uri().to_string();
                key = request.headers()["xi-api-key"].to_str().unwrap().to_owned();
                Ok(response)
            };
            let mut socket = accept_hdr_async(stream, look).await.unwrap();
            let mut samples = 0;
            while let Some(Ok(Message::Text(message))) = socket.next().await {
                let message: Value = serde_json::from_str(&message).unwrap();
                assert_eq!(message["sample_rate"], 16_000);
                let sound = BASE64_STANDARD.decode(text(&message, "/audio_base_64"));
                samples += sound.unwrap().len() / 2;
                if message["commit"] == true {
                    for answer in &answers {
                        let answer = Message::text(answer.to_string());
                        socket.send(answer).await.unwrap();
                    }
                }
            }
            (path, key, samples)
        });
        (Url::parse(&base).unwrap(), heard)
    }

    fn headers() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("xi-api-key", "canary".parse().unwrap());
        headers
    }

    #[tokio::test]
    async fn the_text_is_there_once_somebody_has_finished() {
        let (base, server) = server(vec![
            json!({ "message_type": "session_started", "session_id": "1", "config": {} }),
            json!({ "message_type": "partial_transcript", "text": "Open" }),
            json!({ "message_type": "committed_transcript", "text": " Open Chrome. " }),
        ])
        .await;
        let mut live = connect(&base, &headers(), "kn").await.unwrap();
        // More than one message may hold.
        live.hear(&vec![7; RATE as usize * 3 / 2]).await.unwrap();
        live.hear(&[7; 8000]).await.unwrap();
        let said = live.finish().await.unwrap();
        assert_eq!(said.text, "Open Chrome.");
        let cost = said.usage.reported_cost.unwrap();
        assert!(
            (cost - 2.0 / 3600.0 * DOLLARS_AN_HOUR).abs() < 1e-9,
            "{cost}"
        );

        let (path, key, samples) = server.await.unwrap();
        assert_eq!((key.as_str(), samples), ("canary", RATE as usize * 2));
        assert!(path.starts_with("/v1/speech-to-text/realtime?"), "{path}");
        for part in [
            "model_id=scribe_v3_live",
            "language_code=kn",
            "commit_strategy=manual",
        ] {
            assert!(path.contains(part), "{path}");
        }
    }

    #[tokio::test]
    async fn trouble_is_no_text() {
        let quota = json!({ "message_type": "quota_exceeded", "error": "No credits" });
        let (base, _server) = server(vec![quota]).await;
        let live = connect(&base, &headers(), "en").await.unwrap();
        assert_eq!(live.finish().await.unwrap_err(), ProviderError::NoCredit);
        // Nobody is there.
        let nobody = Url::parse("http://127.0.0.1:9/").unwrap();
        assert!(connect(&nobody, &headers(), "en").await.is_err());
    }

    #[test]
    fn it_is_as_secure_as_everything_else() {
        assert!(matches!(secure(), Ok(Connector::Rustls(_))));
        let base = Url::parse(crate::elevenlabs::BASE_URL).unwrap();
        assert_eq!(address(&base, "en").unwrap().scheme(), "wss");
    }
}
