//! What spoken words mean. A few of them act by themselves. Everything else is
//! a request, and a request needs more care: a microphone also hears the
//! people and the screens around it.

use crate::agent::Situation;

/// With fewer words than this, something heard by the way is not a request.
const LEAST_WORDS: usize = 2;
/// A command is said by itself, and not inside a sentence to someone else.
const LONGEST_COMMAND: usize = 4;

/// Words people put around a command. They carry nothing.
const FILLERS: &[&str] = &[
    "can", "could", "dev", "hey", "it", "just", "now", "ok", "okay", "please", "sky", "skydev",
    "so", "task", "thank", "thanks", "that", "the", "this", "uh", "um", "would", "you",
];

/// What was said, as far as Sky-Dev acts on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// No words, or none that mean anything.
    Nothing,
    Stop,
    Pause,
    Continue,
    /// Anything else, in the speaker's own words. `words` counts the ones
    /// that carry meaning.
    Request {
        text: String,
        words: usize,
    },
}

/// Why something that was said is not acted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// There is nothing to do with it.
    Nothing,
    /// A word in passing does not start a task.
    TooShort,
    /// A task changes only when the talk key says the words are for Sky-Dev.
    NeedsKey,
}

/// What Sky-Dev does about something that was said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Stop,
    Pause,
    Resume,
    /// Starts a task.
    Start(String),
    /// Changes the running task.
    Tell(String),
    Ignore(Why),
}

impl Action {
    /// For the log, where the words themselves do not belong.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Start(_) => "start",
            Self::Tell(_) => "tell",
            Self::Ignore(_) => "nothing",
        }
    }
}

/// Reads the text that speech-to-text made of an utterance.
pub fn understand(text: &str) -> Said {
    // Marks inside a word stay with it: in many scripts they are part of how
    // the word is written.
    let words: Vec<String> = text
        .split(ends_a_word)
        .map(|word| {
            word.chars()
                .filter(|character| character.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect();
    let core: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|word| !FILLERS.contains(word))
        .collect();
    let Some(first) = core.first() else {
        return Said::Nothing;
    };
    if words.len() <= LONGEST_COMMAND {
        // "Stop, stop!" is still one command.
        let command = if core.iter().all(|word| word == first) {
            &core[..1]
        } else {
            &core[..]
        };
        match command {
            ["stop" | "cancel" | "abort" | "halt"] => return Said::Stop,
            ["pause" | "wait"] | ["hold", "on"] => return Said::Pause,
            ["continue" | "resume" | "play"] | ["go" | "carry", "on"] | ["go", "ahead"] => {
                return Said::Continue;
            }
            _ => {}
        }
    }
    Said::Request {
        text: text.trim().to_owned(),
        words: core.len(),
    }
}

/// Decides what to do. `held` says the talk key was down, so the words were
/// meant for Sky-Dev.
pub fn decide(situation: Situation, said: Said, held: bool) -> Action {
    match (situation, said) {
        (_, Said::Nothing) => Action::Ignore(Why::Nothing),
        // There is nothing to stop, pause or continue.
        (Situation::Idle, Said::Stop | Said::Pause | Said::Continue) => {
            Action::Ignore(Why::Nothing)
        }
        (Situation::Working | Situation::Paused, Said::Stop) => Action::Stop,
        (Situation::Working, Said::Pause) => Action::Pause,
        (Situation::Paused, Said::Continue) => Action::Resume,
        // It is so already.
        (Situation::Paused, Said::Pause) | (Situation::Working, Said::Continue) => {
            Action::Ignore(Why::Nothing)
        }
        (Situation::Idle, Said::Request { text, words }) => {
            if held || words >= LEAST_WORDS {
                Action::Start(text)
            } else {
                Action::Ignore(Why::TooShort)
            }
        }
        (Situation::Working | Situation::Paused, Said::Request { text, .. }) => {
            if held {
                Action::Tell(text)
            } else {
                Action::Ignore(Why::NeedsKey)
            }
        }
    }
}

/// An apostrophe does not: "don't" is one word.
fn ends_a_word(character: char) -> bool {
    character.is_whitespace()
        || (character.is_ascii_punctuation() && character != '\'')
        || matches!(
            character,
            '–' | '—' | '…' | '।' | '，' | '。' | '、' | '¿' | '¡'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str, words: usize) -> Said {
        Said::Request {
            text: text.to_owned(),
            words,
        }
    }

    #[test]
    fn a_few_words_are_commands() {
        for (text, said) in [
            ("Stop.", Said::Stop),
            ("stop", Said::Stop),
            ("STOP!", Said::Stop),
            ("Stop, stop, stop!", Said::Stop),
            ("Please stop.", Said::Stop),
            ("Stop it now.", Said::Stop),
            ("Stop the task.", Said::Stop),
            ("Sky-Dev, stop.", Said::Stop),
            ("Can you stop?", Said::Stop),
            ("Cancel.", Said::Stop),
            ("Abort!", Said::Stop),
            ("Halt.", Said::Stop),
            ("Pause.", Said::Pause),
            ("Wait.", Said::Pause),
            ("Hold on.", Said::Pause),
            ("Okay, pause.", Said::Pause),
            ("Continue.", Said::Continue),
            ("Resume.", Said::Continue),
            ("Go on.", Said::Continue),
            ("Carry on.", Said::Continue),
            ("Go ahead.", Said::Continue),
            ("Play.", Said::Continue),
            ("Please continue the task.", Said::Continue),
        ] {
            assert_eq!(understand(text), said, "{text}");
        }
    }

    #[test]
    fn silence_and_courtesy_mean_nothing() {
        for text in [
            "",
            "   ",
            ".",
            "…",
            "Thank you.",
            "Thanks!",
            "Okay.",
            "Um, uh.",
        ] {
            assert_eq!(understand(text), Said::Nothing, "{text}");
        }
    }

    #[test]
    fn everything_else_is_a_request_in_the_speakers_words() {
        for (text, words) in [
            ("Open the calculator.", 2),
            (" Open Notepad ", 2),
            ("Hello.", 1),
            ("Don't stop.", 2),
            ("Don’t stop.", 2),
            ("Stop the music.", 2),
            ("Wait for the page, then press Save.", 6),
            ("Play the first video.", 3),
            // Too long to be a command by itself.
            ("Okay so now you can please continue.", 1),
            ("ಕ್ಯಾಲ್ಕುಲೇಟರ್ ತೆರೆಯಿರಿ", 2),
        ] {
            assert_eq!(understand(text), request(text.trim(), words), "{text}");
        }
    }

    #[test]
    fn what_is_done_depends_on_the_task() {
        use Situation::{Idle, Paused, Working};
        let nothing = Action::Ignore(Why::Nothing);
        let open = || request("Open Notepad", 2);
        let hello = || request("Hello", 1);
        for (situation, said, held, action) in [
            (Idle, Said::Nothing, false, nothing.clone()),
            (Working, Said::Nothing, true, nothing.clone()),
            // Commands are for a task.
            (Idle, Said::Stop, false, nothing.clone()),
            (Idle, Said::Pause, true, nothing.clone()),
            (Idle, Said::Continue, false, nothing.clone()),
            (Working, Said::Stop, false, Action::Stop),
            (Paused, Said::Stop, false, Action::Stop),
            (Working, Said::Stop, true, Action::Stop),
            (Working, Said::Pause, false, Action::Pause),
            (Paused, Said::Pause, false, nothing.clone()),
            (Paused, Said::Continue, false, Action::Resume),
            (Working, Said::Continue, false, nothing.clone()),
            // A request starts a task only when nothing runs.
            (
                Idle,
                open(),
                false,
                Action::Start("Open Notepad".to_owned()),
            ),
            (Idle, open(), true, Action::Start("Open Notepad".to_owned())),
            (Idle, hello(), false, Action::Ignore(Why::TooShort)),
            (Idle, hello(), true, Action::Start("Hello".to_owned())),
            // What the room says does not change a task.
            (Working, open(), false, Action::Ignore(Why::NeedsKey)),
            (Paused, open(), false, Action::Ignore(Why::NeedsKey)),
            (
                Working,
                open(),
                true,
                Action::Tell("Open Notepad".to_owned()),
            ),
            (
                Paused,
                open(),
                true,
                Action::Tell("Open Notepad".to_owned()),
            ),
        ] {
            assert_eq!(
                decide(situation, said.clone(), held),
                action,
                "{situation:?}, {said:?}, held: {held}"
            );
        }
    }

    #[test]
    fn the_log_never_gets_the_words() {
        let secret = "my bank password is 1234";
        for action in [
            Action::Start(secret.to_owned()),
            Action::Tell(secret.to_owned()),
        ] {
            assert!(!action.name().contains("bank"));
        }
    }
}
