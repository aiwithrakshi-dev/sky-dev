//! The user, reached through the agent and its card.

use std::{
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use sky_core::{Confirmation, Event, HandedBack, Language, Person};
use sky_providers::{ProviderId, Timing, Usage};
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use super::{
    Current, Ready,
    view::{self, Permission, Question, Theirs},
};
use crate::{
    history::{self, Spent},
    models::{Choice, Models},
    panel,
    voice::{self, Woken},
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
    /// it goes, and the card may still show the task before it.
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
        let language = voice::language(&self.app);
        let aloud = self.is_spoken().then(|| read_out(&question, language));
        // Takes the question away again, also when the time is up.
        let _shown = Shown {
            app: &self.app,
            id,
            aloud: aloud.is_some(),
        };
        let is_paused = self.single
            && self
                .app
                .state::<Current>()
                .task()
                .is_some_and(|task| task.session.is_paused());
        view::update(&self.app, |view| {
            view.ask(question);
            // They have moved the mouse before it was clear that there is something to ask.
            if is_paused {
                view.pause(false);
            }
        });
        // It may have been closed while it worked.
        voice::wake(&self.app, Woken::ForAQuestion);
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
        if !self.single {
            view::update(&self.app, |view| view.used(&usage, choice.model.price));
        }
        let (app, name, choice) = (self.app.clone(), self.name.clone(), choice.clone());
        let kept = self.kept();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = app.state::<Models>().record(&name, kept, &choice, usage) {
                tracing::error!(%error, "could not save the usage");
            }
        });
    }
}

/// A question as it is read out. The number that belongs to a yes is only on the
/// screen, and is never read out: somebody who has not seen the question must not be able
/// to allow anything.
fn read_out(question: &Question, language: Language) -> String {
    let text = &question.text;
    match &question.permission {
        _ if question.theirs == Some(Theirs::Surely) => {
            format!("{text} {}", language.do_it_yourself())
        }
        _ if question.theirs == Some(Theirs::Perhaps) || question.budget.is_some() => {
            format!("{text} {}", language.press_a_button())
        }
        Some(permission) if permission.only_shows => {
            language.shall_i_show(text, &permission.reason)
        }
        Some(permission) => language.may_i(text, &permission.reason, permission.number.is_some()),
        // It listens when it has asked.
        None => text.clone(),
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
        let can_be_said = confirmation.can_be_said && voice::allow::takes_a_yes();
        let permission = Permission {
            app: confirmation.place.app.clone(),
            window: confirmation.place.window.clone(),
            risk: confirmation.risk,
            reason: confirmation.reason.to_owned(),
            seconds: confirmation.time.as_secs(),
            only_shows: confirmation.only_shows,
            number: can_be_said.then(voice::allow::number),
        };
        self.ask(confirmation.step.clone(), Some(permission), None, None)
            .await
            == Answer::Yes
    }

    fn time_to_hear(&self, step: &str, reason: &'static str, only_shows: bool) -> Duration {
        if !self.is_spoken() {
            return Duration::ZERO;
        }
        let language = voice::language(&self.app);
        let text = if only_shows {
            language.shall_i_show(step, reason)
        } else {
            language.may_i(step, reason, true)
        };
        voice::time_to_hear(&self.app, &text)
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
        let text = voice::language(&self.app).budget_is_spent().to_owned();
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

    fn question(text: &str) -> Question {
        Question {
            id: 1,
            text: text.to_owned(),
            permission: None,
            theirs: None,
            budget: None,
        }
    }

    #[test]
    fn a_question_is_read_out_with_how_to_answer_it() {
        let read_out = |question: &Question| super::read_out(question, Language::English);
        let permission = Permission {
            app: "Mail".to_owned(),
            window: "New message".to_owned(),
            risk: None,
            reason: "this may send or publish something".to_owned(),
            seconds: 30,
            only_shows: false,
            number: Some("4 7".to_owned()),
        };
        let may_i = |permission: &Permission| Question {
            permission: Some(permission.clone()),
            ..question("Click “Send” in Mail")
        };
        let said = read_out(&may_i(&permission));
        assert_eq!(
            said,
            "Do you allow this? I ask because this may send or publish something. Say yes and the number that is on the screen, or press a button. It is about this: Click “Send” in Mail."
        );
        // Whoever only hears it cannot allow it.
        assert!(!said.contains('4') && !said.contains('7'));
        let by_hand = Permission {
            number: None,
            ..permission.clone()
        };
        let said = read_out(&may_i(&by_hand));
        assert!(said.contains("Answer with a button"), "{said}");
        let shows = Permission {
            only_shows: true,
            ..by_hand
        };
        let said = read_out(&may_i(&shows));
        assert!(said.starts_with("Do you want to see how"), "{said}");
        assert!(said.contains("trying to trick you"), "{said}");

        assert_eq!(
            read_out(&question("Which Anna do you mean?")),
            "Which Anna do you mean?"
        );
        for (theirs, how) in [
            (Theirs::Surely, Language::English.do_it_yourself()),
            (Theirs::Perhaps, Language::English.press_a_button()),
        ] {
            let asked = Question {
                theirs: Some(theirs),
                ..question("Your password?")
            };
            assert_eq!(read_out(&asked), format!("Your password? {how}"));
        }
    }
}
