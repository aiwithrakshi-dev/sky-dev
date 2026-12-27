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

use sky_core::{Exchange, Manner, Talk, Talked, is_a_bare_secret, may_teach};
use sky_providers::{CancellationToken, ProviderError};
use tauri::{AppHandle, Manager};
use tokio::time::sleep;

use super::{
    Current, TO_HEAR_BY_ITSELF, Told, after_step,
    commands::{NO_REQUEST, checked_request},
    hears_esc, is_at_work, name, prepare, start, view,
};
use crate::{
    history, memory,
    models::{Models, ModelsError, blocking},
    voice::{self, Line},
};

/// How many of the last things that were said are remembered, and for how long. After
/// that, the next thing begins a new conversation.
const REMEMBERED: usize = 8;
const FORGOTTEN_AFTER: Duration = Duration::from_secs(10 * 60);
/// Somebody who reads out a code takes a breath in the middle of it, and Sky-Dev may have
/// answered by then.
const A_BREATH: Duration = Duration::from_secs(15);
/// But whoever was answered may have another number to say: "56", and then "63". A code that
/// comes in parts has at least so many letters and digits.
const SHORTEST_IN_PARTS: usize = 6;
const SPENT: &str = "Your budget for today is used up. You can change it in Settings, under Usage.";

/// What was said lately, and what is being answered right now.
#[derive(Default)]
pub struct Conversation(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// The latest last.
    before: VecDeque<(Instant, Exchange)>,
    now: Option<Now>,
    /// The parts of a code that was not taken, and when the last one came.
    refused: Option<(Instant, String)>,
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

    /// Whether this is the rest of a code: "482", and after a breath "913". Each part by
    /// itself looks like nothing.
    fn completes_a_code(&mut self, said: &str, now: Instant) -> bool {
        let is_fresh = |at: &Instant| now.saturating_duration_since(*at) < A_BREATH;
        let is_long = |parts: &str| {
            let letters = parts.chars().filter(|letter| letter.is_alphanumeric());
            letters.count() >= SHORTEST_IN_PARTS
        };
        let refused = self.refused.take().filter(|(at, _)| is_fresh(at));
        let answers = self.now.as_ref().map(|now| now.said.clone());
        let answered = self.before.back().filter(|(at, _)| is_fresh(at));
        let was_answered = refused.is_none() && answers.is_none();
        let earlier = refused
            .map(|(_, parts)| parts)
            .or(answers)
            .or_else(|| answered.map(|(_, exchange)| exchange.said.clone()));
        let parts = earlier.map(|earlier| format!("{earlier} {said}"));
        self.refused = parts
            .filter(|parts| is_a_bare_secret(parts) && (!was_answered || is_long(parts)))
            .map(|parts| (now, parts));
        self.refused.is_some()
    }

    /// What is said now. As long as nothing was answered, it goes on from what came before:
    /// people pause to think, and press Enter in the middle. But whoever types after they
    /// have said something was understood wrongly. What is only said in the room while
    /// something typed is being answered never gets here: see [`answers_in_writing`].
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
                if has_begun || before.spoken && !spoken {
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

/// In which language Sky-Dev talks, what it is called, what was said before, and what it has
/// learned earlier that may help with this wish.
pub async fn manner(app: &AppHandle, wish: &str) -> Manner {
    Manner {
        language: voice::language(app),
        name: voice::short_name(app),
        before: with(app, |inner| inner.lately(Instant::now())),
        known: memory::for_a_wish(app, wish).await,
    }
}

/// Answers, or starts a task. Returns at once, unless the words themselves are no good.
pub fn begin(app: &AppHandle, told: Told) -> Result<(), ModelsError> {
    let text = checked_request(&told.text)?;
    if with(app, |inner| inner.completes_a_code(&text, Instant::now())) {
        // Its first part is not answered either.
        voice::stop_thinking(app);
        return Err(ModelsError::Told(NO_REQUEST.to_owned()));
    }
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
        // Whoever reads that they were misunderstood presses Esc twice, and there may be no
        // task yet that would hear it.
        let hears_esc = hears_esc(&app, &cancel);
        let (_watching, ended) = tokio::join!(hears_esc, answer(&app, told, &cancel));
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
        if is_at_work(&app) {
            sleep(TO_HEAR_BY_ITSELF).await;
        } else if spoken {
            // Esc also ends the answer.
            voice::until_quiet(&app).await;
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
        start(app, told, mode, goes_on).await?;
        // They may have pressed Esc in the very moment in which it began, or have said more.
        if cancel.is_cancelled()
            && let Some(task) = app.state::<Current>().task()
        {
            task.session.stop();
        }
        Ok(())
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
    let manner = manner(app, &told.text).await;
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
    let standing = choices.standing();
    let talk = Talk {
        planner: &prepared.planner,
        model: &planner.model.id,
        said: &told.text,
        manner: &manner,
        instructions: &standing,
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
    let name_in_usage = title.clone();
    let own = app.clone();
    let provider = planner.provider;
    tauri::async_runtime::spawn_blocking(move || {
        let recorded = own.state::<Models>().record(&title, kept, &planner, usage);
        if let Err(error) = recorded {
            tracing::error!(%error, "could not save the usage");
        }
    });
    match talked {
        Talked::Answer(answered) => {
            if may_teach(&told.text) {
                memory::learn(
                    app,
                    memory::Happened {
                        said: told.text,
                        steps: Vec::new(),
                        answered,
                        worked: true,
                        title: name_in_usage,
                        kept,
                    },
                );
            }
            Ok(())
        }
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
    fn a_second_line_goes_on_from_the_first() {
        for (typed_first, typed_then, goes_on) in [
            (true, true, true),
            // With its name, or the talk key down.
            (true, false, true),
            // It was misheard, and now they type it.
            (false, true, false),
        ] {
            let mut inner = Inner::default();
            let (_, first) = inner.begins("Tell Ana".to_owned(), !typed_first, 1, false);
            let (said, _) = inner.begins("we are closed".to_owned(), !typed_then, 2, false);
            let together = "Tell Ana we are closed";
            assert_eq!(
                said == together,
                goes_on,
                "{typed_first} {typed_then} {said}"
            );
            assert!(first.is_cancelled());
        }
    }

    #[test]
    fn a_code_in_two_parts_is_one() {
        let mut inner = Inner::default();
        let start = Instant::now();
        assert!(!inner.completes_a_code("482.", start));
        // The first part is still being answered.
        inner.begins("482.".to_owned(), true, 1, false);
        assert!(inner.completes_a_code("9", start));
        // The rest is not taken either, although nothing is left of the first part.
        inner.ends(1);
        assert!(inner.completes_a_code("13.", start + A_BREATH / 2));
        assert!(!inner.completes_a_code("Open my mail.", start + A_BREATH / 2));
        assert!(!inner.completes_a_code("13.", start + A_BREATH / 2));

        // Or it was answered a moment ago.
        inner.remember(
            start,
            Exchange {
                said: "482.".to_owned(),
                answered: "What about it?".to_owned(),
            },
        );
        assert!(!inner.completes_a_code("Call that number.", start));
        assert!(inner.completes_a_code("913.", start));
        assert!(!inner.completes_a_code("913.", start + A_BREATH * 2));
    }

    #[test]
    fn two_short_numbers_are_two_answers() {
        let start = Instant::now();
        for (first, then) in [("56.", "63."), ("15.", "90."), ("42.", "180.")] {
            let mut inner = Inner::default();
            inner.remember(
                start,
                Exchange {
                    said: first.to_owned(),
                    answered: "Right! What is 9 times 7?".to_owned(),
                },
            );
            assert!(!inner.completes_a_code(then, start), "{first} {then}");
            // Right after each other, they may be a PIN.
            inner.begins(first.to_owned(), true, 1, false);
            assert!(inner.completes_a_code(then, start), "{first} {then}");
        }
    }
}
