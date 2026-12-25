//! Turns speech into text on this computer, with OpenAI's open Whisper models
//! and whisper.cpp. No sound leaves the computer.
//!
//! [`Whisper`] looks after the models. It downloads one when the user asks for
//! it, compares it with the checksum in this crate each time it is loaded, and
//! frees the memory when nobody has spoken for a while. [`LocalTranscriber`]
//! makes it a [`Transcriber`](sky_providers::Transcriber) like the ones that
//! providers offer.

mod catalog;
mod download;
mod engine;
mod error;
mod library;
mod sound;
#[cfg(test)]
mod tests;
mod text;
mod transcriber;

pub use catalog::{MODELS, Model};
pub use download::Progress;
pub use engine::{Language, check, languages};
pub use error::WhisperError;
pub use library::Whisper;
pub use transcriber::LocalTranscriber;
