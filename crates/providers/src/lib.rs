//! Talks to model providers over plain HTTP, with keys the user brings.
//!
//! [`Client`] speaks to every provider. The modules named after a wire format
//! only translate between JSON and the types in `types`, so they are tested
//! without a network.

mod anthropic;
mod chat;
mod client;
mod elevenlabs;
mod error;
mod live;
mod openai;
mod price;
mod speech;
mod sse;
mod types;
mod wire;

pub use client::Client;
pub use elevenlabs::best_hearing_model;
pub use error::{Permission, ProviderError};
pub use live::Live;
pub use price::{PRICES_FROM, Price};
pub use tokio_util::sync::CancellationToken;
pub use types::{
    Decision, Input, ModelInfo, ProviderId, Question, Reply, Request, Spoken, Stop, Timing, Tool,
    ToolCall, ToolResult, Transcript, Turn, Usage, VoiceInfo,
};

pub type Result<T> = std::result::Result<T, ProviderError>;

/// Plans the next step from the conversation, the screen and the tools.
#[async_trait::async_trait]
pub trait Planner: Send + Sync {
    /// Calls `on_text` with each piece of text as it arrives. Dropping out
    /// through `cancel` closes the connection at once.
    async fn plan(
        &self,
        request: &Request,
        on_text: &(dyn for<'t> Fn(&'t str) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<Reply>;
}

/// Picks one of a few answers, quickly.
#[async_trait::async_trait]
pub trait Decider: Send + Sync {
    /// An error means there is no answer. Treat it as the safest option.
    async fn decide(
        &self,
        model: &str,
        question: &Question,
        cancel: &CancellationToken,
    ) -> Result<Decision>;
}

/// Turns speech into text.
#[async_trait::async_trait]
pub trait Transcriber: Send + Sync {
    /// `wav` is a complete sound file. Silence gives an empty text.
    /// `language` is what is spoken in it, such as "en", "hi" or "kn". `None`
    /// if the model has to find that out.
    async fn transcribe(
        &self,
        model: &str,
        language: Option<&str>,
        wav: &[u8],
        cancel: &CancellationToken,
    ) -> Result<Transcript>;
}

/// Turns text into speech.
#[async_trait::async_trait]
pub trait Speaker: Send + Sync {
    /// `on_sound` gets the samples as they are made, one channel at 24 kHz. Returns when
    /// all of them were handed over. After `cancel` there are no more.
    async fn speak(
        &self,
        text: &str,
        on_sound: &mut (dyn FnMut(Vec<i16>) + Send),
        cancel: &CancellationToken,
    ) -> Result<()>;
}
