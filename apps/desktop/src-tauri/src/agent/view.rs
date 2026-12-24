//! What the panel shows. Rust keeps it, and the page only draws it.

use std::sync::PoisonError;

use serde::Serialize;
use sky_core::StepReport;
use tauri::{AppHandle, Emitter, Manager};

use super::Current;
use crate::{panel, preferences::ModeName};

const EVENT: &str = "task";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    phase: Phase,
    /// A pause that ends when the user stops using the computer.
    continues_alone: bool,
    mode: ModeName,
    /// What the user asked for.
    request: String,
    /// What is happening right now.
    activity: String,
    warning: Option<String>,
    steps: Vec<StepView>,
    question: Option<Question>,
    result: Option<TaskResult>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Working,
    Paused,
    Ended,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StepView {
    number: u32,
    description: String,
    purpose: String,
    /// Why this step would not simply happen.
    caution: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: u64,
    pub text: String,
    /// Set if it is a request for permission.
    pub permission: Option<Permission>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Permission {
    pub reason: String,
    /// Silence for this long means no.
    pub seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
struct TaskResult {
    worked: bool,
    text: String,
}

impl View {
    pub fn start(&mut self, request: &str, mode: ModeName) {
        *self = Self {
            phase: Phase::Working,
            mode,
            request: request.to_owned(),
            activity: "Starting…".to_owned(),
            ..Self::default()
        };
    }

    pub fn end(&mut self, (worked, text): (bool, String)) {
        self.phase = Phase::Ended;
        self.activity.clear();
        self.question = None;
        self.result = Some(TaskResult { worked, text });
    }

    pub fn warn(&mut self, warning: &str) {
        self.warning = Some(warning.to_owned());
    }

    pub fn set_activity(&mut self, activity: &str) {
        activity.clone_into(&mut self.activity);
    }

    pub fn pause(&mut self, continues_alone: bool) {
        // The task may have ended in the meantime.
        if [Phase::Working, Phase::Paused].contains(&self.phase) {
            self.phase = Phase::Paused;
            self.continues_alone = continues_alone;
        }
    }

    pub fn resume(&mut self) {
        if self.phase == Phase::Paused {
            self.phase = Phase::Working;
        }
    }

    pub fn ask(&mut self, question: Question) {
        self.question = Some(question);
    }

    /// Takes a question away, unless a newer one has replaced it.
    pub fn answered(&mut self, id: u64) {
        if self.question.as_ref().is_some_and(|open| open.id == id) {
            self.question = None;
        }
    }

    pub fn add_step(&mut self, report: &StepReport) {
        let caution = if report.for_the_user {
            Some("Sky-Dev would leave this to you.".to_owned())
        } else {
            report
                .would_ask
                .map(|reason| format!("Sky-Dev would ask you first, because {reason}."))
        };
        self.steps.push(StepView {
            number: report.number,
            description: report.description.clone(),
            purpose: report.purpose.clone(),
            caution,
        });
    }
}

/// Changes what the panel shows.
pub fn update(app: &AppHandle, change: impl FnOnce(&mut View)) {
    let current = app.state::<Current>();
    let view = {
        let mut view = current.view.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut view);
        view.clone()
    };
    if let Err(error) = app.emit_to(panel::LABEL, EVENT, view) {
        tracing::error!(%error, "could not update the panel");
    }
}

pub fn current(app: &AppHandle) -> View {
    app.state::<Current>()
        .view
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}
