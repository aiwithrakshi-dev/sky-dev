//! Controls a running task from outside.

use std::{
    collections::VecDeque,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use sky_providers::CancellationToken;
use tokio::sync::{Notify, watch};

/// Shared between the task and whoever controls it.
#[derive(Debug)]
pub struct Session {
    cancel: CancellationToken,
    paused: watch::Sender<bool>,
    /// How often it was paused.
    pauses: AtomicU64,
    instructions: Mutex<VecDeque<String>>,
    arrived: Notify,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            cancel: CancellationToken::new(),
            paused: watch::Sender::new(false),
            pauses: AtomicU64::new(0),
            instructions: Mutex::default(),
            arrived: Notify::new(),
        }
    }
}

impl Session {
    /// Ends the task at once, whatever it is doing. Cannot be undone.
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    /// Lets the current step finish thinking, but does nothing until
    /// [`resume`](Self::resume).
    pub fn pause(&self) {
        self.pauses.fetch_add(1, Ordering::Relaxed);
        self.paused.send_replace(true);
    }

    pub fn resume(&self) {
        self.paused.send_replace(false);
    }

    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Changes when the user takes over. What was planned before may be wrong
    /// after that.
    pub(crate) fn pauses(&self) -> u64 {
        self.pauses.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        *self.paused.borrow()
    }

    /// Changes the task while it runs. Takes priority over the current plan,
    /// and continues a paused task.
    pub fn instruct(&self, text: String) {
        self.queue().push_back(text);
        self.arrived.notify_one();
        self.resume();
    }

    pub(crate) fn cancel(&self) -> &CancellationToken {
        &self.cancel
    }

    pub(crate) async fn until_running(&self) {
        // Fails only if the sender is gone, which `self` owns.
        let _ = self.paused.subscribe().wait_for(|paused| !paused).await;
    }

    pub(crate) async fn until_instructed(&self) {
        // Notified before, or for an instruction that was already taken.
        while self.queue().is_empty() {
            self.arrived.notified().await;
        }
    }

    pub(crate) fn has_instructions(&self) -> bool {
        !self.queue().is_empty()
    }

    pub(crate) fn take_instructions(&self) -> Vec<String> {
        self.queue().drain(..).collect()
    }

    fn queue(&self) -> std::sync::MutexGuard<'_, VecDeque<String>> {
        self.instructions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}
