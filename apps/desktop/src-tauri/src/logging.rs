//! Structured JSON logs, one file a day, with secrets removed before anything
//! reaches the disk.

use std::{
    borrow::Cow,
    io::{self, Write},
    path::Path,
    sync::Arc,
};

use regex::Regex;
use tracing::level_filters::LevelFilter;
use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{InitError, Rotation},
};
use tracing_subscriber::{
    filter::Targets, fmt::MakeWriter, layer::SubscriberExt, util::SubscriberInitExt,
};

const DAYS_KEPT: usize = 7;

#[derive(Debug, thiserror::Error)]
pub enum LoggingError {
    #[error("the log file could not be created: {0}. Check that the disk is not full")]
    File(#[from] InitError),
    #[error("a redaction pattern is invalid: {0}")]
    Pattern(#[from] regex::Error),
    #[error("logging was already started: {0}")]
    AlreadyStarted(#[from] tracing_subscriber::util::TryInitError),
}

/// Starts logging to `directory`. Keep the returned guard for as long as the
/// app runs: dropping it writes out the last lines and stops logging.
pub fn init(directory: &Path) -> Result<WorkerGuard, LoggingError> {
    let file = tracing_appender::rolling::Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("sky-dev")
        .filename_suffix("log")
        .max_log_files(DAYS_KEPT)
        .build(directory)?;
    let (writer, guard) = tracing_appender::non_blocking(file);
    let writer = Redacting {
        inner: writer,
        redactor: Arc::new(Redactor::new()?),
    };

    let own_level = if cfg!(debug_assertions) {
        LevelFilter::DEBUG
    } else {
        LevelFilter::INFO
    };
    tracing_subscriber::registry()
        .with(
            Targets::new()
                .with_default(LevelFilter::WARN)
                .with_target("sky", own_level),
        )
        .with(
            tracing_subscriber::fmt::layer()
                .json()
                .with_ansi(false)
                .with_writer(writer),
        )
        .try_init()?;

    let print_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!(%panic, "Sky-Dev crashed");
        print_panic(panic);
    }));
    Ok(guard)
}

/// Replaces API keys, tokens and passwords with `[REDACTED]`.
///
/// This is the last line of defence. Code must still never log a secret.
struct Redactor {
    rules: [(Regex, &'static str); 3],
}

impl Redactor {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            rules: [
                // Keys with a known shape: OpenAI, Anthropic, OpenRouter, ElevenLabs,
                // Google.
                (
                    Regex::new(r"\bsk[-_][A-Za-z0-9_-]{8,}|\bAIza[A-Za-z0-9_-]{20,}")?,
                    "[REDACTED]",
                ),
                (
                    Regex::new(r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]+")?,
                    "Bearer [REDACTED]",
                ),
                // name=value and "name":"value", also when the quotes are escaped.
                (
                    Regex::new(
                        r#"(?ix)
                        ( [a-z0-9_-]*
                          (?: api[_-]?key | authorization | secret | password | passwd
                            | (?:access|auth|refresh|id)[_-]?token )
                          (?:\\?")? \s* [:=] \s* (?:\\?")? )
                        (?: (?:basic|bearer) \s+ )?
                        [^\s"\\,}]+"#,
                    )?,
                    "${1}[REDACTED]",
                ),
            ],
        })
    }

    fn redact<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let mut text = Cow::Borrowed(text);
        for (pattern, replacement) in &self.rules {
            if let Cow::Owned(redacted) = pattern.replace_all(&text, *replacement) {
                text = Cow::Owned(redacted);
            }
        }
        text
    }
}

struct Redacting<W> {
    inner: W,
    redactor: Arc<Redactor>,
}

impl<'a, W: MakeWriter<'a>> MakeWriter<'a> for Redacting<W> {
    type Writer = Redacting<W::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        Redacting {
            inner: self.inner.make_writer(),
            redactor: Arc::clone(&self.redactor),
        }
    }
}

impl<W: Write> Write for Redacting<W> {
    // The subscriber writes each event with one call, so a secret is never
    // split between two buffers.
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buffer);
        self.inner
            .write_all(self.redactor.redact(&text).as_bytes())?;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing_subscriber::layer::SubscriberExt;

    use super::{Redacting, Redactor};

    #[test]
    fn secrets_are_removed() {
        let redactor = Redactor::new().unwrap();
        // The values are made up, and split so secret scanners stay quiet.
        let cases = [
            ("OpenAI key", concat!("sk", "-proj-CANARY0123456789")),
            ("Anthropic key", concat!("sk", "-ant-api03-CANARY_01-23")),
            ("OpenRouter key", concat!("sk", "-or-v1-CANARY0123456789")),
            ("ElevenLabs key", concat!("sk", "_CANARY0123456789abcdef")),
            (
                "Google key",
                concat!("AI", "zaCANARY0123456789012345678901"),
            ),
            ("bearer header", "Authorization: Bearer CANARY.abc.def"),
            ("basic header", "authorization: Basic CANARY=="),
            ("header map", r#"{"x-api-key": "CANARY"}"#),
            ("escaped JSON", r#"{"body":"{\"api_key\":\"CANARY\"}"}"#),
            ("environment", "OPENAI_API_KEY=CANARY"),
            ("password", "password = CANARY"),
            ("access token", r#""access_token":"CANARY""#),
        ];
        for (name, line) in cases {
            let redacted = redactor.redact(line);
            assert!(!redacted.contains("CANARY"), "{name}: {redacted}");
            assert!(redacted.contains("[REDACTED]"), "{name}: {redacted}");
        }
    }

    #[test]
    fn ordinary_lines_are_unchanged() {
        let redactor = Redactor::new().unwrap();
        for line in [
            r#"{"level":"INFO","fields":{"message":"started","version":"0.1.0"}}"#,
            "input_tokens=1200 output_tokens=80",
            "task-list opened, risk-free action",
            "risk_of_the_step, task_id=12345678, disk_is_nearly_full",
        ] {
            assert_eq!(redactor.redact(line), line);
        }
    }

    #[derive(Clone, Default)]
    struct Memory(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Memory {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(buffer)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn logged_events_are_redacted_and_still_valid_json() {
        let memory = Memory::default();
        let output = memory.clone();
        let layer = tracing_subscriber::fmt::layer()
            .json()
            .with_ansi(false)
            .with_writer(Redacting {
                inner: move || memory.clone(),
                redactor: Arc::new(Redactor::new().unwrap()),
            });
        let subscriber = tracing_subscriber::registry().with(layer);

        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(api_key = "CANARY", header = "Bearer CANARY", "request sent");
        });

        let written = String::from_utf8(output.0.lock().unwrap().clone()).unwrap();
        assert!(!written.contains("CANARY"), "{written}");
        let event: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(event["fields"]["message"], "request sent");
    }
}
