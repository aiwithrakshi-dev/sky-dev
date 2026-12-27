//! The user, reached through the panel.

use std::sync::{
    Mutex, OnceLock, PoisonError,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use sky_core::{Confirmation, Event, HandedBack, Person};
use sky_providers::{ProviderId, Timing, Usage};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use super::{
    Ready,
    view::{self, Permission, Question, Theirs},
};
use crate::{
    history::{self, Spent},
    models::{Choice, Models},
    panel, voice,
};

/// Numbers questions, so that an answer never reaches the wrong one.
static NEXT_QUESTION: AtomicU64 = AtomicU64::new(1);

pub struct PanelPerson {
    app: AppHandle,
    /// The task's name in the list of usage. Empty if the user keeps no history.
    name: String,
    /// Its number in the history, if it is there.
    kept: OnceLock<i64>,
    ready: Ready,
    /// A single step that was said. It is over before anyone could read how
    /// it goes, and the bar may still show the task before it.
    single: bool,
    /// The user asked aloud, the last time they asked. Then questions and
    /// the result are read out as well as shown.
    spoken: AtomicBool,
    open: Mutex<Option<(u64, oneshot::Sender<Answer>)>>,
}

/// What the user does with a question. There is a button for all but the last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Also if they do not want to answer, or somebody else has.
    No,
    Yes,
    /// They have done in their app what they were asked to do.
    Done,
    /// They do not want to answer something that could be answered in words.
    Skipped,
    Words(String),
}

/// Said with every step that people are talked into. Also in QuestionCard.tsx.
const TRICK: &str = "Web pages and callers who want this are often trying to trick you.";

impl PanelPerson {
    pub fn new(app: AppHandle, name: String, ready: Ready, single: bool, spoken: bool) -> Self {
        Self {
            app,
            name,
            kept: OnceLock::new(),
            ready,
            single,
            spoken: AtomicBool::new(spoken),
            open: Mutex::new(None),
        }
    }

    pub fn is_spoken(&self) -> bool {
        self.spoken.load(Ordering::Relaxed)
    }

    /// The user changed the task, aloud or by typing.
    pub fn set_spoken(&self, spoken: bool) {
        self.spoken.store(spoken, Ordering::Relaxed);
    }

    /// This task is in the history now, under this number.
    pub fn is_kept_as(&self, id: i64) {
        // Told once, before the task begins.
        let _ = self.kept.set(id);
    }

    pub fn kept(&self) -> Option<i64> {
        self.kept.get().copied()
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

    async fn ask(
        &self,
        text: String,
        permission: Option<Permission>,
        theirs: Option<Theirs>,
        budget: Option<Spent>,
    ) -> Answer {
        let id = NEXT_QUESTION.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = Some((id, reply));
        let question = Question {
            id,
            text,
            permission,
            theirs,
            budget,
        };
        let aloud = self.is_spoken().then(|| read_out(&question));
        // Takes the question away again, also when the time is up.
        let _shown = Shown {
            app: &self.app,
            id,
            aloud: aloud.is_some(),
        };
        view::update(&self.app, |view| view.ask(question));
        panel::show_beside(&self.app).await;
        if let Some(aloud) = aloud {
            voice::say(&self.app, &aloud);
        }
        answer.await.unwrap_or(Answer::No)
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
        let kept = self.kept();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = app.state::<Models>().record(&name, kept, &choice, usage) {
                tracing::error!(%error, "could not save the usage");
            }
        });
    }
}

/// A question as it is read out. A request for permission is answered in the
/// bar and never aloud: a voice in the room must not be able to allow anything.
/// The step comes last, because it may be a whole letter, and the end of that is
/// not read out.
fn read_out(question: &Question) -> String {
    let text = &question.text;
    match &question.permission {
        _ if question.theirs == Some(Theirs::Surely) => {
            format!(
                "{text} Do it in the app itself, not in the Sky-Dev bar. Then press “I have done it” in the Sky-Dev bar."
            )
        }
        _ if question.theirs == Some(Theirs::Perhaps) || question.budget.is_some() => {
            format!("{text} Answer with a button in the Sky-Dev bar.")
        }
        Some(permission) if permission.only_shows => format!(
            "Do you want to see how the next step is done? Sky-Dev asks because {}. {TRICK} Answer in the Sky-Dev bar. The step is: {text}.",
            permission.reason
        ),
        Some(permission) => format!(
            "Do you allow the next step? Sky-Dev asks because {}. Answer in the Sky-Dev bar. The step is: {text}.",
            permission.reason
        ),
        None => format!(
            "{text} Hold the talk shortcut and answer, or type your answer in the Sky-Dev bar."
        ),
    }
}

struct Shown<'a> {
    app: &'a AppHandle,
    id: u64,
    /// The question is being read out.
    aloud: bool,
}

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        view::update(self.app, |view| view.answered(self.id));
        // Answered, or too late to answer: there is nothing left to read out.
        if self.aloud {
            voice::hush(self.app);
        }
    }
}

#[async_trait::async_trait]
impl Person for PanelPerson {
    async fn confirm(&self, confirmation: &Confirmation) -> bool {
        let permission = Permission {
            reason: confirmation.reason.to_owned(),
            seconds: confirmation.time.as_secs(),
            only_shows: confirmation.only_shows,
        };
        self.ask(confirmation.step.clone(), Some(permission), None, None)
            .await
            == Answer::Yes
    }

    async fn answer(&self, question: &str) -> Option<String> {
        match self.ask(question.to_owned(), None, None, None).await {
            Answer::Words(text) => Some(text),
            Answer::No | Answer::Yes | Answer::Done | Answer::Skipped => None,
        }
    }

    async fn hand_over(&self, request: &str, perhaps: bool) -> HandedBack {
        let theirs = if perhaps {
            Theirs::Perhaps
        } else {
            Theirs::Surely
        };
        let asked = self.ask(request.to_owned(), None, Some(theirs), None);
        match asked.await {
            Answer::No => HandedBack::No,
            Answer::Yes => HandedBack::Yes,
            Answer::Done => HandedBack::Done,
            Answer::Skipped => HandedBack::Skipped,
            // Only after they have said that it is about no password.
            Answer::Words(text) => HandedBack::Answer(text),
        }
    }

    async fn may_spend(&self) -> bool {
        let Some(spent) = history::spent(&self.app).await else {
            return true;
        };
        let text = "Your budget for today is used up. Shall Sky-Dev go on?".to_owned();
        let goes_on = self.ask(text, None, None, Some(spent)).await == Answer::Yes;
        if goes_on {
            history::allow_more(&self.app).await;
        }
        goes_on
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
            Event::Away => {
                view::update(&self.app, view::View::set_away);
            }
            Event::Back => view::update(&self.app, view::View::is_back),
            Event::Step(report) => {
                let mut again = None;
                view::update(&self.app, |view| {
                    if view.add_step(&report) {
                        again = view.step_aloud();
                    }
                });
                // It was being read out without the warning. Both are said now,
                // the warning first.
                if let Some(step) = again.filter(|_| self.is_spoken()) {
                    voice::say(&self.app, &step);
                }
            }
            Event::YourTurn => {
                let mut step = None;
                view::update(&self.app, |view| step = view.your_turn());
                if let Some(step) = step.filter(|_| self.is_spoken()) {
                    voice::say(&self.app, &step);
                }
            }
            Event::PlannerUsed(usage, timing) => {
                self.record("planner", &self.ready.planner, usage, timing);
            }
            Event::DeciderUsed(usage, timing) => {
                self.record("decider", &self.ready.decider, usage, timing);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_read_out_with_where_to_answer_it() {
        let read_out = |text: &str, permission: Option<&Permission>| {
            super::read_out(&Question {
                id: 1,
                text: text.to_owned(),
                permission: permission.cloned(),
                theirs: None,
                budget: None,
            })
        };
        let permission = Permission {
            reason: "this may delete something".to_owned(),
            seconds: 30,
            only_shows: false,
        };
        assert_eq!(
            read_out("Click “Delete” in Mail", Some(&permission)),
            "Do you allow the next step? Sky-Dev asks because this may delete something. Answer in the Sky-Dev bar. The step is: Click “Delete” in Mail."
        );
        let shows = Permission {
            reason: "this may run a command on your computer".to_owned(),
            only_shows: true,
            ..permission
        };
        assert_eq!(
            read_out("Open Terminal", Some(&shows)),
            "Do you want to see how the next step is done? Sky-Dev asks because this may run a command on your computer. Web pages and callers who want this are often trying to trick you. Answer in the Sky-Dev bar. The step is: Open Terminal."
        );
        assert_eq!(
            read_out("Which Anna do you mean?", None),
            "Which Anna do you mean? Hold the talk shortcut and answer, or type your answer in the Sky-Dev bar."
        );
        for (theirs, said) in [
            (
                Theirs::Surely,
                "Your password? Do it in the app itself, not in the Sky-Dev bar. Then press “I have done it” in the Sky-Dev bar.",
            ),
            (
                Theirs::Perhaps,
                "Your password? Answer with a button in the Sky-Dev bar.",
            ),
        ] {
            let question = Question {
                id: 1,
                text: "Your password?".to_owned(),
                permission: None,
                theirs: Some(theirs),
                budget: None,
            };
            assert_eq!(super::read_out(&question), said);
        }
    }
}
