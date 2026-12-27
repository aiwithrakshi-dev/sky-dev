//! A pretend computer with a mail app, and models that follow a script. The
//! real agent runs against them, so whole tasks can be tested without a
//! screen, a model or a network.

// A crash is how a test fails.
#![allow(clippy::unwrap_used)]

mod computer;
mod mail;
mod models;
mod person;

pub use computer::FakeComputer;
pub use mail::{MailApp, SCREEN};
pub use models::{
    Script, ScriptedDecider, ScriptedPlanner, call, fails, hangs, meanwhile, says, says_and_calls,
    together,
};
pub use person::{Answers, FakePerson};
