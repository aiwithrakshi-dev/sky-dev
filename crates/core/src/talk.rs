//! Talking with the user without looking at the computer. Most of what people say to
//! somebody they talk with needs no look at the screen, and an answer without one is
//! there much sooner. If there is something to do or to see after all, the model says
//! so, and a task begins with the user's own words.

use std::{
    fmt,
    sync::{Mutex, PoisonError},
};

use serde_json::json;
use sky_providers::{
    CancellationToken, Input, Planner, Request, Result, Stop, Timing, Tool, Turn, Usage,
};

use crate::{Language, Lesson, prompt};

/// Room for the model to think a little, and to answer in a few sentences.
const REPLY_TOKENS: u32 = 4000;
const USE_COMPUTER: &str = "use_computer";
/// Where a sentence ends, if a space or nothing follows.
const ENDS: [char; 5] = ['.', '!', '?', '।', '。'];

/// How Sky-Dev talks, and what it was told before.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manner {
    pub language: Language,
    /// What the user calls it. Empty if they have given it no name.
    pub name: String,
    /// What was said in this conversation so far, the latest last.
    pub before: Vec<Exchange>,
    /// What it has learned earlier and may need now.
    pub known: Vec<Lesson>,
}

/// Something that the user has said, and what they were told.
#[derive(Clone, PartialEq, Eq)]
pub struct Exchange {
    pub said: String,
    pub answered: String,
}

/// What people say does not belong in a log.
impl fmt::Debug for Exchange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Exchange").finish_non_exhaustive()
    }
}

/// What came of something that was said.
#[derive(Clone, PartialEq, Eq)]
pub enum Talked {
    /// It was only talk, and this is the whole answer.
    Answer(String),
    /// There is something to do on the computer, or to look at.
    Work,
    /// Both replies were empty or in another language.
    Nothing,
}

impl fmt::Debug for Talked {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Answer(_) => "Answer",
            Self::Work => "Work",
            Self::Nothing => "Nothing",
        })
    }
}

/// What to talk about, and with whom.
pub struct Talk<'a> {
    pub planner: &'a dyn Planner,
    pub model: &'a str,
    /// What the user has just said.
    pub said: &'a str,
    pub manner: &'a Manner,
    /// What the user always wants, in their own words. May be empty.
    pub instructions: &'a str,
    /// The day and the time, in words.
    pub now: &'a str,
}

impl Talk<'_> {
    /// Asks the model. `on_sentence` gets each sentence as soon as it is there, so that
    /// it can be said while the next one is written. Sentences in another language than
    /// the chosen one are held back, and the model is asked once more, as it is after an
    /// empty reply.
    pub async fn go(
        &self,
        on_sentence: &(dyn Fn(String) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<(Talked, Usage, Timing)> {
        let (first, usage, timing) = self.ask("", on_sentence, cancel).await?;
        if let Some(talked) = first {
            return Ok((talked, usage, timing));
        }
        let language = self.manner.language.name();
        let again = format!(
            "\n\n(Your last reply was empty or not in {language}. Answer in {language} only.)"
        );
        let (second, more, _) = self.ask(&again, on_sentence, cancel).await?;
        // Not a task instead: that takes pictures of the screen, and nobody has said that
        // there is something to see.
        let talked = second.unwrap_or(Talked::Nothing);
        Ok((talked, sum(usage, more), timing))
    }

    /// `None` if the reply was empty or in another language.
    async fn ask(
        &self,
        reminder: &str,
        on_sentence: &(dyn Fn(String) + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<(Option<Talked>, Usage, Timing)> {
        let said = format!("{}{reminder}", prompt::said(self.said));
        let before = prompt::before(&self.manner.before);
        let request = Request {
            model: self.model.to_owned(),
            system: prompt::talk(self.manner, self.instructions, self.now),
            turns: vec![Turn::User(
                before.into_iter().chain([said]).map(Input::Text).collect(),
            )],
            tools: vec![Tool {
                name: USE_COMPUTER,
                description: "Lets you see the screen and use the mouse and the keyboard for what the person has just said. Call it whenever they want something done, opened, written, changed, found or looked up, or ask about something that is on their screen.",
                schema: json!({ "type": "object", "properties": {}, "additionalProperties": false }),
            }],
            answer_schema: None,
            max_tokens: REPLY_TOKENS,
        };
        let sentences = Sentences::new(self.manner.language);
        let on_text = |text: &str| {
            for sentence in sentences.push(text) {
                on_sentence(sentence);
            }
        };
        let reply = self.planner.plan(&request, &on_text, cancel).await?;
        let works = reply.stop == Stop::CallsTools
            && reply.calls.iter().any(|call| call.name == USE_COMPUTER);
        if works {
            // It says what it is about to do, and nothing follows that sentence.
            let last = sentences.rest().filter(|_| !sentences.is_foreign());
            if let Some(last) = last.filter(|last| self.manner.language.fits(last)) {
                on_sentence(last);
            }
            return Ok((Some(Talked::Work), reply.usage, reply.timing));
        }
        let answer = reply.text.trim();
        if answer.is_empty() || sentences.is_foreign() || !self.manner.language.fits(answer) {
            return Ok((None, reply.usage, reply.timing));
        }
        if let Some(last) = sentences.rest() {
            on_sentence(last);
        }
        let talked = Talked::Answer(answer.to_owned());
        Ok((Some(talked), reply.usage, reply.timing))
    }
}

/// What two requests used together.
fn sum(one: Usage, other: Usage) -> Usage {
    let cost = [one.reported_cost, other.reported_cost];
    Usage {
        input: one.input + other.input,
        cached_input: one.cached_input + other.cached_input,
        cache_write: one.cache_write + other.cache_write,
        output: one.output + other.output,
        reported_cost: cost.into_iter().flatten().reduce(|one, other| one + other),
    }
}

/// Puts the pieces of a reply together to sentences.
struct Sentences {
    language: Language,
    state: Mutex<Written>,
}

#[derive(Default)]
struct Written {
    text: String,
    /// There was a sentence in another language. Nothing more is handed out.
    foreign: bool,
}

impl Sentences {
    fn new(language: Language) -> Self {
        Self {
            language,
            state: Mutex::default(),
        }
    }

    /// Adds a piece. Gives the sentences that are complete now.
    fn push(&self, piece: &str) -> Vec<String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.text.push_str(piece);
        let mut whole = Vec::new();
        while !state.foreign
            && let Some(end) = end_of_sentence(&state.text)
        {
            let sentence: String = state.text.drain(..end).collect();
            let sentence = sentence.trim();
            if !self.language.fits(sentence) {
                state.foreign = true;
            } else if !sentence.is_empty() {
                whole.push(sentence.to_owned());
            }
        }
        whole
    }

    /// What is left at the end of a reply that is in the right language.
    fn rest(&self) -> Option<String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let rest = std::mem::take(&mut state.text);
        let rest = rest.trim();
        (!rest.is_empty()).then(|| rest.to_owned())
    }

    fn is_foreign(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.foreign
    }
}

/// Where the first sentence of a text ends. `None` while nobody can tell: "3." may go
/// on as "3.5", so it takes the space after it.
fn end_of_sentence(text: &str) -> Option<usize> {
    let mut letters = text.char_indices().peekable();
    while let Some((_, letter)) = letters.next() {
        let next = letters.peek().copied();
        if let Some((at, next)) = next
            && (letter == '\n' || (ENDS.contains(&letter) && next.is_whitespace()))
        {
            return Some(at);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(language: Language, pieces: &[&str]) -> (Vec<String>, Option<String>, bool) {
        let sentences = Sentences::new(language);
        let whole = pieces
            .iter()
            .flat_map(|piece| sentences.push(piece))
            .collect();
        (whole, sentences.rest(), sentences.is_foreign())
    }

    #[test]
    fn a_sentence_is_handed_out_as_soon_as_it_is_there() {
        let (whole, rest, foreign) = read(
            Language::English,
            &["It is 3", ".5 degrees. Ta", "ke a coat", ". Bye"],
        );
        assert_eq!(whole, ["It is 3.5 degrees.", "Take a coat."]);
        assert_eq!(rest.as_deref(), Some("Bye"));
        assert!(!foreign);

        let (whole, rest, _) = read(Language::Hindi, &["हाँ। अभी", " करते हैं।"]);
        assert_eq!(whole, ["हाँ।"]);
        assert_eq!(rest.as_deref(), Some("अभी करते हैं।"));

        // Without an end it is one all the same.
        assert_eq!(read(Language::English, &["Yes"]).1.as_deref(), Some("Yes"));
        assert_eq!(read(Language::English, &[]).1, None);
    }

    #[test]
    fn nothing_is_handed_out_in_another_language() {
        let (whole, _, foreign) = read(Language::Kannada, &["Sure. ", "I do that. "]);
        assert!(whole.is_empty() && foreign);
        // What was right is said, and what comes after the wrong one is not.
        let (whole, _, foreign) = read(Language::Kannada, &["ಸರಿ. Sure. ", "ಸರಿ. "]);
        assert_eq!(whole, ["ಸರಿ."]);
        assert!(foreign);
    }

    #[test]
    fn what_was_said_stays_out_of_the_log() {
        let exchange = Exchange {
            said: "my secret".to_owned(),
            answered: "an answer".to_owned(),
        };
        let logged = format!("{exchange:?} {:?}", Talked::Answer("an answer".to_owned()));
        assert!(
            !logged.contains("secret") && !logged.contains("an answer"),
            "{logged}"
        );
    }
}
