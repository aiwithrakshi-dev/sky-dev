//! What the panel shows. Rust keeps it, and the page only draws it.

use std::sync::PoisonError;

use serde::Serialize;
use sky_core::{Deed, StepReport};
use tauri::{AppHandle, Emitter, Manager};

use super::{Current, drawing};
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
    /// There is something on the screen that the user can clear.
    marks: bool,
    /// The bar is near the bottom of the display, so its cards are above it.
    below: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Working,
    /// In a guide: Sky-Dev waits for the user to do the step.
    YourTurn,
    Paused,
    Ended,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StepView {
    number: u32,
    /// Exactly what to do, in Sky-Dev's own words.
    description: String,
    /// What the model says about it.
    purpose: String,
    /// Why this step would not simply happen, or what to be careful about.
    caution: Option<String>,
    /// What there is to do. `None` for something that is only explained.
    deed: Option<Deed>,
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
#[serde(rename_all = "camelCase")]
pub struct Permission {
    pub reason: String,
    /// Silence for this long means no.
    pub seconds: u64,
    /// Nothing happens after a yes. The user is only shown how to do it.
    pub only_shows: bool,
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
            below: self.below,
            ..Self::default()
        };
    }

    /// What the user asked for, last.
    pub fn request(&self) -> &str {
        &self.request
    }

    pub fn end(&mut self, worked: bool, text: String) {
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
        if self.phase == Phase::YourTurn {
            self.phase = Phase::Working;
        }
    }

    /// The user can see the step and is to do it. Returns what is read out to
    /// someone who has asked aloud.
    pub fn your_turn(&mut self) -> Option<String> {
        if ![Phase::Working, Phase::YourTurn].contains(&self.phase) {
            return None;
        }
        self.phase = Phase::YourTurn;
        self.step_aloud()
    }

    pub fn is_their_turn(&self) -> bool {
        self.phase == Phase::YourTurn
    }

    /// The step that the user is to do. The warning comes first, and Sky-Dev's
    /// own English words only if the model has said nothing.
    pub fn step_aloud(&self) -> Option<String> {
        let step = self.steps.last()?;
        let says = if step.purpose.trim().is_empty() {
            &step.description
        } else {
            &step.purpose
        };
        Some(match &step.caution {
            Some(caution) => format!("{caution} {says}"),
            None => says.clone(),
        })
    }

    pub fn pause(&mut self, continues_alone: bool) {
        // The task may have ended in the meantime.
        if [Phase::Working, Phase::YourTurn, Phase::Paused].contains(&self.phase) {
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

    /// Adds a step, or shows the last one anew. Returns a warning that this
    /// one did not have before.
    pub fn add_step(&mut self, report: &StepReport) -> Option<String> {
        let caution = if self.mode == ModeName::Guide {
            drawing::caution(report)
        } else if report.for_the_user {
            Some("Sky-Dev would leave this to you.".to_owned())
        } else {
            report
                .would_ask
                .map(|reason| format!("Sky-Dev would ask you first, because {reason}."))
        };
        let step = StepView {
            number: report.number,
            description: report.description.clone(),
            purpose: report.purpose.clone(),
            caution: caution.clone(),
            deed: report.deed,
        };
        match self.steps.last_mut() {
            Some(last)
                if last.number == report.number && last.deed.is_some() && step.deed.is_some() =>
            {
                let is_new = last.caution != caution;
                *last = step;
                caution.filter(|_| is_new)
            }
            _ => {
                self.steps.push(step);
                None
            }
        }
    }
}

/// Whether there is something on the screen that the user can clear.
pub fn set_marks(app: &AppHandle, marks: bool) {
    if read(app, |view| view.marks) != marks {
        update(app, |view| view.marks = marks);
    }
}

/// Whether the bar is near the bottom of its display.
pub fn set_below(app: &AppHandle, below: bool) {
    if read(app, |view| view.below) != below {
        update(app, |view| view.below = below);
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

pub fn read<T>(app: &AppHandle, read: impl FnOnce(&View) -> T) -> T {
    let current = app.state::<Current>();
    let view = current.view.lock().unwrap_or_else(PoisonError::into_inner);
    read(&view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(number: u32, would_ask: Option<&'static str>) -> StepReport {
        StepReport {
            number,
            description: "Click the button “Send”".to_owned(),
            purpose: "Schicke sie ab.".to_owned(),
            at: None,
            element: None,
            from: None,
            deed: Some(Deed::Click),
            annotation: None,
            would_ask,
            for_the_user: false,
        }
    }

    #[test]
    fn a_guide_waits_for_the_user_and_says_what_to_do() {
        let mut view = View::default();
        view.start("How do I send it?", ModeName::Guide);
        assert_eq!(view.add_step(&report(1, None)), None);
        assert_eq!(view.your_turn().as_deref(), Some("Schicke sie ab."));
        assert!(view.is_their_turn());

        // The Decider had doubts: the same step, now with a warning.
        let warning = "Careful: this may send or publish something.";
        let doubted = report(1, Some("this may send or publish something"));
        assert_eq!(view.add_step(&doubted).as_deref(), Some(warning));
        assert_eq!(view.add_step(&doubted), None);
        assert_eq!(view.steps.len(), 1);
        assert_eq!(
            view.step_aloud().unwrap(),
            format!("{warning} Schicke sie ab.")
        );

        // A pause ends the waiting, and going on does not begin it by itself.
        view.pause(false);
        assert!(!view.is_their_turn());
        assert_eq!(view.your_turn(), None);
        view.resume();
        assert_eq!(view.phase, Phase::Working);
        view.your_turn();
        view.set_activity("Looking at the screen…");
        assert!(!view.is_their_turn());

        // Without words of the model, Sky-Dev's own are said.
        let silent = StepReport {
            purpose: " ".to_owned(),
            ..report(2, None)
        };
        view.add_step(&silent);
        assert_eq!(
            view.step_aloud().as_deref(),
            Some("Click the button “Send”")
        );
        view.end(true, "Done".to_owned());
        assert_eq!(view.your_turn(), None);
    }

    #[test]
    fn a_preview_says_what_sky_dev_would_do() {
        let mut view = View::default();
        view.start("Send it", ModeName::Preview);
        view.add_step(&report(1, Some("this may send or publish something")));
        let caution = view.steps[0].caution.as_deref().unwrap();
        assert!(caution.contains("would ask you first"), "{caution}");
    }
}
