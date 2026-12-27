//! What becomes of something that the user says or types while no task runs. Most of it
//! gets an answer right away. If there is something to do or to look at, a task begins.

use std::{
    collections::VecDeque,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use sky_core::{Exchange, Manner, Talk, Talked};
use sky_providers::{CancellationToken, ProviderError};
use tauri::{AppHandle, Manager};

use super::{Told, after_step, commands::checked_request, name, prepare, start, view};
use crate::{
    history,
    models::{Models, ModelsError, blocking},
    voice::{self, Line},
};

/// How many of the last things that were said are remembered, and for how long. After
/// that, the next thing begins a new conversation.
const REMEMBERED: usize = 8;
const FORGOTTEN_AFTER: Duration = Duration::from_secs(10 * 60);
const SPENT: &str = "Your budget for today is used up. You can change it in Settings, under Usage.";

/// What was said lately, and what is being answered right now.
#[derive(Default)]
pub struct Conversation(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// The latest last.
    before: VecDeque<(Instant, Exchange)>,
    now: Option<Now>,
}

struct Now {
    id: u64,
    said: String,
    /// It was said aloud, and not typed.
    spoken: bool,
    cancel: CancellationToken,
}

static COUNT: AtomicU64 = AtomicU64::new(0);
/// The answer has begun, so what comes next is something new.
static HAS_BEGUN: AtomicBool = AtomicBool::new(false);

fn with<T>(app: &AppHandle, read: impl FnOnce(&mut Inner) -> T) -> T {
    let conversation = app.state::<Conversation>();
    let mut inner = conversation
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    read(&mut inner)
}

impl Inner {
    fn remember(&mut self, now: Instant, exchange: Exchange) {
        self.before.push_back((now, exchange));
        if self.before.len() > REMEMBERED {
            self.before.pop_front();
        }
    }

    fn lately(&mut self, now: Instant) -> Vec<Exchange> {
        let is_over = self
            .before
            .back()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) >= FORGOTTEN_AFTER);
        if is_over {
            self.before.clear();
        }
        let exchanges = self.before.iter();
        exchanges.map(|(_, exchange)| exchange.clone()).collect()
    }

    /// What is said now. Somebody who pauses to think goes on with the same sentence. That
    /// is only so for what is said aloud.
    fn begins(
        &mut self,
        said: String,
        spoken: bool,
        id: u64,
        has_begun: bool,
    ) -> (String, CancellationToken) {
        let said = match self.now.take() {
            Some(before) => {
                before.cancel.cancel();
                if has_begun || !(before.spoken && spoken) {
                    said
                } else {
                    format!("{} {said}", before.said)
                }
            }
            None => said,
        };
        let cancel = CancellationToken::new();
        self.now = Some(Now {
            id,
            said: said.clone(),
            spoken,
            cancel: cancel.clone(),
        });
        (said, cancel)
    }

    /// Whether this one was still the latest. It is over now.
    fn ends(&mut self, id: u64) -> bool {
        self.now.take_if(|now| now.id == id).is_some()
    }
}

/// Whether something is being answered that was typed. Whatever is said meanwhile was not
/// meant to go with it.
pub fn answers_in_writing(app: &AppHandle) -> bool {
    with(app, |inner| {
        inner.now.as_ref().is_some_and(|now| !now.spoken)
    })
}

/// The next thing begins a new conversation.
pub fn forget(app: &AppHandle) {
    with(app, |inner| inner.before.clear());
}

/// Notes what was asked for and what came of it, for whatever is said next.
pub fn remember(app: &AppHandle, said: &str, answered: &str) {
    let exchange = Exchange {
        said: said.to_owned(),
        answered: answered.to_owned(),
    };
    with(app, |inner| inner.remember(Instant::now(), exchange));
}

/// In which language Sky-Dev talks, what it is called, and what was said before.
pub fn manner(app: &AppHandle) -> Manner {
    Manner {
        language: voice::language(app),
        name: voice::short_name(app),
        before: with(app, |inner| inner.lately(Instant::now())),
    }
}

/// Answers, or starts a task. Returns at once, unless the words themselves are no good.
pub fn begin(app: &AppHandle, told: Told) -> Result<(), ModelsError> {
    let text = checked_request(&told.text)?;
    let id = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    let has_begun = HAS_BEGUN.swap(false, Ordering::Relaxed);
    let spoken = told.spoken;
    let (text, cancel) = with(app, |inner| inner.begins(text, spoken, id, has_begun));
    // From here on, "do it" is no longer about the last guide.
    view::update(app, view::View::is_over_and_done);
    voice::show_request(app, &text);
    voice::thinks(app, Some(cancel.clone()));
    let (app, told) = (app.clone(), Told { text, ..told });
    tauri::async_runtime::spawn(async move {
        let ended = answer(&app, told, &cancel).await;
        if !with(&app, |inner| inner.ends(id)) {
            // Something newer is being answered.
            return;
        }
        voice::thinks(&app, None);
        if let Err(error) = ended
            && !cancel.is_cancelled()
        {
            let error = error.to_string();
            voice::show_answer(&app, &error, false);
            if spoken {
                voice::say(&app, &error);
            }
        }
    });
    Ok(())
}

/// Returns once the answer is there, or a task has begun.
async fn answer(
    app: &AppHandle,
    told: Told,
    cancel: &CancellationToken,
) -> Result<(), ModelsError> {
    after_step(app).await;
    let work = async |told: Told, goes_on: bool| {
        let chosen = blocking(app, |models| {
            Ok(crate::preferences::Preferences::load(models)?.mode)
        });
        let mode = voice::mode_for(&told.text, chosen.await?);
        if cancel.is_cancelled() {
            return Ok(());
        }
        start(app, told, mode, goes_on).await
    };
    // Nobody has to be asked whether "open my mail" takes the computer.
    if voice::is_surely_work(&told.text) {
        return work(told, false).await;
    }
    // A task asks whether it may spend more. But it takes pictures before that, which
    // nobody wants for a question.
    if history::spent(app).await.is_some() {
        return Err(ModelsError::Told(SPENT.to_owned()));
    }

    let (prepared, now) = blocking(app, |models| {
        Ok((prepare(models)?, models.database.now_in_words()?))
    })
    .await?;
    let choices = prepared.preferences.choices;
    let planner = prepared.ready.planner;
    let manner = manner(app);
    // It begins with the first sentence, so that nothing is hushed for a task.
    let line: Mutex<Option<Line>> = Mutex::new(None);
    let on_sentence = |sentence: String| {
        if cancel.is_cancelled() {
            return;
        }
        let goes_on = HAS_BEGUN.swap(true, Ordering::Relaxed);
        voice::show_answer(app, &sentence, goes_on);
        if told.spoken {
            let mut line = line.lock().unwrap_or_else(PoisonError::into_inner);
            if !goes_on {
                *line = Line::begin(app);
            }
            if let Some(line) = &*line {
                line.push(&sentence);
            }
        }
    };
    let talk = Talk {
        planner: &prepared.planner,
        model: &planner.model.id,
        said: &told.text,
        manner: &manner,
        instructions: &choices.instructions,
        now: &now,
    };
    let (talked, usage, timing) = match talk.go(&on_sentence, cancel).await {
        Ok(talked) => talked,
        Err(ProviderError::Cancelled) => return Ok(()),
        Err(error) => {
            // The reason inside may quote the request, so it stays out.
            tracing::warn!(%error, "could not answer");
            return Err(ModelsError::Told(error.explain(planner.provider)));
        }
    };
    planner.log_speed("talk", timing);
    let kept = match &talked {
        Talked::Answer(text) => {
            remember(app, &told.text, text);
            history::add_talk(app, &choices, &told.text, text).await
        }
        Talked::Work | Talked::Nothing => None,
    };
    // What is not in the history leaves no words here either.
    let title = if kept.is_some() {
        name(&told.text, &choices)
    } else {
        String::new()
    };
    let own = app.clone();
    let provider = planner.provider;
    tauri::async_runtime::spawn_blocking(move || {
        let recorded = own.state::<Models>().record(&title, kept, &planner, usage);
        if let Err(error) = recorded {
            tracing::error!(%error, "could not save the usage");
        }
    });
    match talked {
        Talked::Answer(_) => Ok(()),
        // It has said what it is about to do, and goes on saying that.
        Talked::Work => work(told, HAS_BEGUN.load(Ordering::Relaxed)).await,
        Talked::Nothing => {
            tracing::warn!("the model has answered with nothing twice");
            Err(ModelsError::Told(
                ProviderError::Unreadable.explain(provider),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(said: &str) -> Exchange {
        Exchange {
            said: said.to_owned(),
            answered: "Yes.".to_owned(),
        }
    }

    #[test]
    fn a_conversation_is_remembered_for_a_while() {
        let mut inner = Inner::default();
        let start = Instant::now();
        assert!(inner.lately(start).is_empty());
        for number in 0..REMEMBERED + 2 {
            inner.remember(start, exchange(&number.to_string()));
        }
        let lately = inner.lately(start);
        assert_eq!(lately.len(), REMEMBERED);
        assert_eq!(lately[0].said, "2");

        // It goes on as long as something is said now and then.
        let later = start + FORGOTTEN_AFTER / 2;
        inner.remember(later, exchange("later"));
        assert_eq!(inner.lately(start + FORGOTTEN_AFTER).len(), REMEMBERED);
        assert!(inner.lately(later + FORGOTTEN_AFTER).is_empty());
        assert!(inner.before.is_empty());
    }

    #[test]
    fn whoever_pauses_goes_on_with_the_same_sentence() {
        let mut inner = Inner::default();
        let begins = |inner: &mut Inner, said: &str, id, has_begun| {
            inner.begins(said.to_owned(), true, id, has_begun)
        };
        let (said, first) = begins(&mut inner, "How far is it", 1, false);
        assert_eq!(said, "How far is it");
        let (said, second) = begins(&mut inner, "to the moon?", 2, false);
        assert_eq!(said, "How far is it to the moon?");
        assert!(first.is_cancelled() && !second.is_cancelled());
        // The first one is over long since, and says nothing about the second.
        assert!(!inner.ends(1));

        // An answer has begun. This is something else.
        let (said, _) = begins(&mut inner, "And to the sun?", 3, true);
        assert_eq!(said, "And to the sun?");
        assert!(second.is_cancelled());
        assert!(inner.ends(3) && !inner.ends(3));
        assert_eq!(begins(&mut inner, "Thanks", 4, false).0, "Thanks");
    }
    #[test]
    fn what_was_typed_and_what_is_said_do_not_mix() {
        for (typed_first, typed_then) in [(true, false), (false, true), (true, true)] {
            let mut inner = Inner::default();
            let (_, first) = inner.begins("Tell Ana".to_owned(), !typed_first, 1, false);
            let (said, _) = inner.begins("we are closed".to_owned(), !typed_then, 2, false);
            assert_eq!(said, "we are closed", "{typed_first} {typed_then}");
            assert!(first.is_cancelled());
        }
    }
}
