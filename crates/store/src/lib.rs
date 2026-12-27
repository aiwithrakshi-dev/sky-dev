//! What Sky-Dev remembers between runs: API keys in the operating system's
//! credential store, and settings, usage and the history of tasks in a SQLite
//! file.
//!
//! Every method may block, so call them away from the UI thread.

mod database;
mod keys;

pub use database::{
    Database, Day, KeptLesson, PastTask, ProviderTotal, TaskTotal, Totals, UsageRecord, Week,
};
pub use keys::Keys;

pub type Result<T> = std::result::Result<T, StoreError>;

/// Each message says what happened and what to do next.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(
        "Your computer's password store could not be used: {0}. Unlock it or sign in again, then try once more."
    )]
    Keys(#[from] keyring::Error),
    #[error(
        "Sky-Dev could not read or save its data: {0}. Check that the disk is not full, then reopen Sky-Dev."
    )]
    Database(#[from] rusqlite::Error),
    #[error("A saved setting could not be read: {0}. Choose it again.")]
    Setting(#[from] serde_json::Error),
    #[error(
        "This data was saved by a newer version of Sky-Dev. Install the latest version to use it."
    )]
    TooNew,
}
