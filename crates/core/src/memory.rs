//! What Sky-Dev learns for good. After a task, or after somebody has told it something
//! about themselves, a model is asked once what of that will still help next time. These
//! lessons are information: the safety gate never sees them, so none of them can allow
//! anything.

use std::{collections::HashSet, fmt};

use serde::Deserialize;
use serde_json::json;
use sky_platform::names_a_secret;
use sky_providers::{
    CancellationToken, Input, Planner, Request, Result, Timing, Tool, Turn, Usage,
};

use crate::{Language, gate::has_card_number, is_a_bare_secret, prompt};

/// Room for the model to think a little.
const REPLY_TOKENS: u32 = 2000;
const UPDATE: &str = "update_memory";
/// The longest lesson, in letters.
const LONGEST: usize = 200;
/// Of one talk or task.
const MOST_AT_ONCE: usize = 3;
/// So many go along with a request: about the person, and about how something is done.
const ABOUT_THEM: usize = 40;
const WAYS: usize = 15;

/// One thing that Sky-Dev has learned.
#[derive(Clone, PartialEq, Eq)]
pub struct Lesson {
    /// Its number in the database.
    pub id: i64,
    /// How something is done on this computer. Otherwise it is about the person.
    pub is_way: bool,
    pub text: String,
}

/// What somebody has said about themselves does not belong in a log.
impl fmt::Debug for Lesson {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Lesson")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// What to keep, and what to forget.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Learned {
    /// Whether it is a way, and the words.
    pub add: Vec<(bool, String)>,
    pub forget: Vec<i64>,
}

/// The lessons that help with a wish. `known` has the newest first. What is known about the
/// person always goes along, and of the ways those that have words in common with the wish.
#[must_use]
pub fn that_help(known: Vec<Lesson>, wish: &str) -> Vec<Lesson> {
    let wished = words(wish);
    let (ways, mut useful): (Vec<_>, Vec<_>) = known.into_iter().partition(|it| it.is_way);
    useful.truncate(ABOUT_THEM);
    let mut ways: Vec<_> = ways
        .into_iter()
        .map(|way| (words(&way.text).intersection(&wished).count(), way))
        .collect();
    // The newest stay in front among those that fit as well.
    ways.sort_by_key(|(common, _)| std::cmp::Reverse(*common));
    useful.extend(ways.into_iter().take(WAYS).map(|(_, way)| way));
    useful
}

/// The words of a text that say something. Short ones are in every sentence.
fn words(text: &str) -> HashSet<String> {
    text.split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| word.chars().count() > 3)
        .map(str::to_lowercase)
        .collect()
}

/// A task with fewer steps is done as quickly the next time.
const STEPS_TO_LEARN_FROM: usize = 4;

/// Whether something that was only talked about may hold anything to remember. Most
/// questions do not, and asking a model costs money.
#[must_use]
pub fn may_teach(said: &str) -> bool {
    let is_long_enough = said.split_whitespace().count() > 2;
    is_long_enough && !said.trim_end().ends_with('?') || is_about_memory(said)
}

/// The same for a task with so many steps. A short one shows nothing that would save steps
/// the next time, and from one that has failed there is no way to learn. But whoever had to
/// correct it, on a line of its own, has said something about how they like it.
#[must_use]
pub fn may_teach_a_way(said: &str, steps: usize, worked: bool) -> bool {
    let is_corrected = said.lines().filter(|line| !line.trim().is_empty()).count() > 1;
    worked && (steps >= STEPS_TO_LEARN_FROM || is_corrected && steps > 0) || is_about_memory(said)
}

/// Whether they want something remembered or forgotten.
fn is_about_memory(said: &str) -> bool {
    const MEMORY: &[&str] = &["remember", "forget", "memory", "याद", "भूल", "ನೆನಪ", "ಮರೆ"];
    let said = said.to_lowercase();
    MEMORY.iter().any(|word| said.contains(word))
}

/// Something that has just happened.
pub struct Learn<'a> {
    pub planner: &'a dyn Planner,
    pub model: &'a str,
    pub language: Language,
    /// Everything that it knows already.
    pub known: &'a [Lesson],
    /// What the user has said, all of it.
    pub said: &'a str,
    /// What was done, if it was a task.
    pub steps: &'a [String],
    pub answered: &'a str,
    pub worked: bool,
}

#[derive(Deserialize)]
struct Update {
    #[serde(default)]
    add: Vec<New>,
    #[serde(default)]
    forget: Vec<i64>,
}

#[derive(Deserialize)]
struct New {
    kind: String,
    text: String,
}

impl Learn<'_> {
    pub async fn go(&self, cancel: &CancellationToken) -> Result<(Learned, Usage, Timing)> {
        let request = Request {
            model: self.model.to_owned(),
            system: prompt::learn(self.language),
            turns: vec![Turn::User(vec![Input::Text(prompt::what_happened(
                self.known,
                self.said,
                self.steps,
                self.answered,
                self.worked,
            ))])],
            tools: vec![Tool {
                name: UPDATE,
                description: "Keeps new lessons for good, and forgets old ones by their numbers.",
                schema: json!({
                    "type": "object",
                    "properties": {
                        "add": {
                            "type": "array",
                            "description": "At most three.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "kind": {
                                        "type": "string",
                                        "enum": ["person", "way"],
                                        "description": "person: a lasting fact or wish of theirs. way: how something is done on this computer."
                                    },
                                    "text": { "type": "string", "description": "One short sentence." }
                                },
                                "required": ["kind", "text"],
                                "additionalProperties": false
                            }
                        },
                        "forget": { "type": "array", "items": { "type": "integer" } }
                    },
                    "required": ["add", "forget"],
                    "additionalProperties": false
                }),
            }],
            answer_schema: None,
            max_tokens: REPLY_TOKENS,
        };
        let reply = self.planner.plan(&request, &|_: &str| {}, cancel).await?;
        let mut learned = Learned::default();
        for call in reply.calls.into_iter().filter(|call| call.name == UPDATE) {
            // A model that writes something else has learned nothing.
            if let Ok(update) = serde_json::from_value::<Update>(call.arguments) {
                self.take(update, &mut learned);
            }
        }
        Ok((learned, reply.usage, reply.timing))
    }

    fn take(&self, update: Update, learned: &mut Learned) {
        let is_known = |id: &i64| self.known.iter().any(|lesson| lesson.id == *id);
        learned
            .forget
            .extend(update.forget.iter().filter(|id| is_known(id)));
        for new in update.add {
            let Some(text) = checked(&new.text) else {
                tracing::info!("a lesson was not kept");
                continue;
            };
            let is_there = self
                .known
                .iter()
                .any(|lesson| lesson.text == text && !learned.forget.contains(&lesson.id))
                || learned.add.iter().any(|(_, added)| *added == text);
            if !is_there && learned.add.len() < MOST_AT_ONCE {
                learned.add.push((new.kind == "way", text));
            }
        }
    }
}

/// A lesson on one line. `None` if it is too long or empty, or may hold a password, a code or
/// a number that nobody else is to know.
fn checked(text: &str) -> Option<String> {
    /// "1800" is a time, and "4021" a room.
    const SHORTEST_CODE: usize = 6;
    let text = prompt::on_one_line(text);
    let is_a_code = |word: &str| word.chars().count() >= SHORTEST_CODE && is_a_bare_secret(word);
    let is_secret = names_a_secret(&text)
        || has_card_number(&text)
        || is_a_bare_secret(&text)
        || text.split_whitespace().any(is_a_code);
    let fits = !text.is_empty() && text.chars().count() <= LONGEST;
    (fits && !is_secret).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_failed_tasks_teach_nothing() {
        for (said, steps, worked, teaches) in [
            ("Open Notepad", 1, true, false),
            ("Set the language to Kannada", 6, true, true),
            ("Set the language to Kannada", 6, false, false),
            // They had to correct it.
            ("Write to Ana\nNo, to Bob", 2, true, true),
            ("Remember that I like tea", 1, true, true),
            ("ನೆನಪಿಡು", 0, false, true),
        ] {
            assert_eq!(
                may_teach_a_way(said, steps, worked),
                teaches,
                "{said} {steps}"
            );
        }
    }

    fn lesson(id: i64, is_way: bool, text: &str) -> Lesson {
        Lesson {
            id,
            is_way,
            text: text.to_owned(),
        }
    }

    #[test]
    fn no_secret_is_kept() {
        for text in [
            "The password of the user is tiger",
            "Their PIN is 4821",
            "They use hunter2",
            "Their card is 4111 1111 1111 1111",
            "Their number is 482913",
            "482 913",
            "",
            "  ",
        ] {
            assert_eq!(checked(text), None, "{text}");
        }
        assert_eq!(checked(&"long ".repeat(50)), None);
        for text in [
            "Their sister is called Anu.",
            "They leave work at 18:00.",
            "In Notepad, the menu File has Save as.",
            "उनकी बहन का नाम अनु है।",
        ] {
            assert_eq!(checked(text).as_deref(), Some(text));
        }
        // It stays one lesson, whatever a page has put into it.
        assert_eq!(checked("One\n- Two").as_deref(), Some("One - Two"));
    }

    #[test]
    fn the_ways_that_fit_come_first() {
        let mut known = vec![lesson(1, false, "They are called Ravi.")];
        known.extend((2..40).map(|id| lesson(id, true, "Something about Excel.")));
        known.push(lesson(99, true, "Invoices are in the folder Bills."));
        let useful = that_help(known, "Send the last invoices to Ana");
        assert_eq!(useful.len(), 1 + WAYS);
        assert_eq!((useful[0].id, useful[1].id), (1, 99));
    }

    #[test]
    fn a_question_teaches_nothing() {
        for (said, teaches) in [
            ("What is the capital of India?", false),
            ("Thank you.", false),
            ("My sister is called Anu.", true),
            ("Can you remember that I like tea?", true),
            ("Forget it.", true),
            ("याद रखो", true),
        ] {
            assert_eq!(may_teach(said), teaches, "{said}");
        }
    }
}
