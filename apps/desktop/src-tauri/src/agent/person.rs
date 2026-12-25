//! The user, reached through the panel.

use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicU64, Ordering},
};

use sky_core::{Confirmation, Event, Person};
use sky_providers::{ProviderId, Timing, Usage};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use super::{
    Ready,
    view::{self, Permission, Question},
};
use crate::{
    models::{Choice, Models},
    panel,
};

/// Numbers questions, so that an answer never reaches the wrong one.
static NEXT_QUESTION: AtomicU64 = AtomicU64::new(1);

pub struct PanelPerson {
    app: AppHandle,
    /// The task's name in the list of usage.
    name: String,
    ready: Ready,
    /// A single step that was said. It is over before anyone could read how
    /// it goes, and the bar may still show the task before it.
    single: bool,
    open: Mutex<Option<(u64, oneshot::Sender<Answer>)>>,
}

/// `None` means no, or no answer.
type Answer = Option<String>;

impl PanelPerson {
    pub fn new(app: AppHandle, name: String, ready: Ready, single: bool) -> Self {
        Self {
            app,
            name,
            ready,
            single,
            open: Mutex::new(None),
        }
    }

    pub fn planner(&self) -> ProviderId {
        self.ready.planner.provider
    }

    /// Passes on the user's answer, if that question is still open.
    pub fn receive(&self, id: u64, answer: Answer) {
        let open = self
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take_if(|(open, _)| *open == id);
        if let Some((_, reply)) = open {
            // The agent may have given up waiting.
            let _ = reply.send(answer);
        }
    }

    async fn ask(&self, text: String, permission: Option<Permission>) -> Answer {
        let id = NEXT_QUESTION.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = Some((id, reply));
        // Takes the question away again, also when the time is up.
        let _shown = Shown { app: &self.app, id };
        view::update(&self.app, |view| {
            view.ask(Question {
                id,
                text,
                permission,
            });
        });
        panel::show(&self.app);
        answer.await.ok().flatten()
    }

    fn record(&self, role: &'static str, choice: &Choice, usage: Usage, timing: Timing) {
        tracing::info!(
            role,
            model = choice.model.id,
            first_ms = timing.first.as_millis() as u64,
            total_ms = timing.total.as_millis() as u64,
            "model replied"
        );
        let (app, name, choice) = (self.app.clone(), self.name.clone(), choice.clone());
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = app.state::<Models>().record(&name, &choice, usage) {
                tracing::error!(%error, "could not save the usage");
            }
        });
    }
}

struct Shown<'a> {
    app: &'a AppHandle,
    id: u64,
}

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        view::update(self.app, |view| view.answered(self.id));
    }
}

#[async_trait::async_trait]
impl Person for PanelPerson {
    async fn confirm(&self, confirmation: &Confirmation) -> bool {
        let permission = Permission {
            reason: confirmation.reason.to_owned(),
            seconds: confirmation.time.as_secs(),
        };
        self.ask(confirmation.step.clone(), Some(permission))
            .await
            .is_some()
    }

    async fn answer(&self, question: &str) -> Option<String> {
        self.ask(question.to_owned(), None).await
    }

    fn tell(&self, event: Event) {
        match event {
            Event::Looking | Event::Planning | Event::Step(_) if self.single => {}
            Event::Looking => {
                view::update(&self.app, |view| {
                    view.set_activity("Looking at the screen…")
                });
            }
            Event::Planning => {
                view::update(&self.app, |view| {
                    view.set_activity("Planning the next step…")
                });
            }
            // The steps say it better than the model's thoughts in between.
            Event::Says(_) => {}
            Event::Step(report) => view::update(&self.app, |view| view.add_step(&report)),
            Event::PlannerUsed(usage, timing) => {
                self.record("planner", &self.ready.planner, usage, timing);
            }
            Event::DeciderUsed(usage, timing) => {
                self.record("decider", &self.ready.decider, usage, timing);
            }
        }
    }
}
