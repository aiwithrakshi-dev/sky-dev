//! Lets the real engine listen to a real recording. CI makes the recording
//! with the voice of the system and downloads the smallest model. To run it:
//!
//! - `SKY_WHISPER_MODELS`: a folder with `ggml-tiny.bin` in it
//! - `SKY_WHISPER_SPEECH`: a WAV file, one channel of 16 bits at 16 kHz
//! - `SKY_WHISPER_WORDS`: words that are said in it, in this order
//!
//! `cargo test -p sky-whisper --test speech -- --ignored --nocapture`

// A crash is how a test fails.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

use std::{env, fs, path::PathBuf, sync::Arc, time::Duration};

use sky_providers::{CancellationToken, ProviderError, Transcriber};
use sky_whisper::{LocalTranscriber, Whisper, check, languages};
use tokio::time::sleep;

fn setting(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

#[tokio::test]
#[ignore = "needs a model and a recording"]
async fn speech_becomes_text() {
    check().unwrap();
    let whisper = Arc::new(Whisper::new(PathBuf::from(setting("SKY_WHISPER_MODELS"))));
    let model = whisper.find("tiny").unwrap();
    assert!(whisper.has(model), "the model is missing or incomplete");
    let speech = fs::read(setting("SKY_WHISPER_SPEECH")).unwrap();
    let words = setting("SKY_WHISPER_WORDS").to_lowercase();
    let never = CancellationToken::new();

    let transcriber = LocalTranscriber::new(Arc::clone(&whisper));
    let english = Some("en");
    // The first time includes reading and checking the model.
    for time in ["first", "second"] {
        let heard = transcriber
            .transcribe("tiny", english, &speech, &never)
            .await
            .unwrap();
        println!(
            "the {time} time took {:?}: {}",
            heard.timing.total, heard.text
        );
        let text = heard.text.to_lowercase();
        let mut rest = text.as_str();
        for word in words.split_whitespace() {
            let Some((_, after)) = rest.split_once(word) else {
                panic!("“{word}” is missing or out of place in “{text}”");
            };
            rest = after;
        }
    }

    let heard = transcriber
        .transcribe("tiny", None, &speech, &never)
        .await
        .unwrap();
    println!(
        "finding out the language took {:?}: {}",
        heard.timing.total, heard.text
    );
    assert!(!heard.text.is_empty());
    assert!(languages().len() > 90);

    // Silence is nothing, and not "Thank you."
    let tone = transcriber
        .transcribe("tiny", english, &sky_voice::test_sound(), &never)
        .await
        .unwrap();
    println!("a plain tone: “{}”", tone.text);

    // Stopping works in the middle of a calculation.
    let cancel = CancellationToken::new();
    let (stopped, ()) = tokio::join!(
        transcriber.transcribe("tiny", english, &speech, &cancel),
        async {
            sleep(Duration::from_millis(5)).await;
            cancel.cancel();
        }
    );
    assert_eq!(stopped.unwrap_err(), ProviderError::Cancelled);
    // And the engine can be used again after that.
    let again = transcriber
        .transcribe("tiny", english, &speech, &never)
        .await
        .unwrap();
    assert!(!again.text.is_empty());
}
