//! What spoken words mean. A few of them act by themselves, and some name one
//! step that needs no plan. Everything else is a request, and a request needs
//! more care: a microphone also hears the people and the screens around it.

use sky_core::{Direction, Step};
use sky_platform::{Key, parse_keys};

use crate::agent::Situation;

/// With fewer words than this, something heard by the way is not a request.
const LEAST_WORDS: usize = 2;
/// A command is said by itself, and not inside a sentence to someone else.
const LONGEST_COMMAND: usize = 4;
/// How far "scroll down" turns the wheel, in notches.
const SCROLL: u8 = 5;
const SCROLL_A_BIT: u8 = 2;
const SCROLL_A_LOT: u8 = 10;
/// Nobody says a shortcut with more keys than this.
const MOST_KEYS: usize = 4;
/// Longer than this, and it is a sentence and not a name.
const LONGEST_APP_NAME: usize = 3;
const LONGEST_WINDOW_NAME: usize = 4;
/// Goes with a step where a model would give its reason.
const PURPOSE: &str = "The person said this as a command.";

/// Words people put around a command. They carry nothing.
const FILLERS: &[&str] = &[
    "can", "could", "dev", "hey", "it", "just", "now", "ok", "okay", "please", "sky", "skydev",
    "so", "task", "thank", "thanks", "that", "the", "this", "uh", "um", "would", "you",
];
/// What speech models write when there was only noise, without the
/// [`FILLERS`]. They learned to listen from films with subtitles.
const SUBTITLES: &[&[&str]] = &[
    &["for", "watching"],
    &["much", "for", "watching"],
    &["subtitles", "by", "amara", "org", "community"],
];
/// Words that point at something on the screen. What follows them is not the
/// name of an app or a window, and finding it takes a look.
const POINTERS: &[&str] = &[
    "a",
    "all",
    "an",
    "another",
    "any",
    "each",
    "every",
    "first",
    "her",
    "his",
    "it",
    "last",
    "my",
    "new",
    "next",
    "other",
    "our",
    "previous",
    "second",
    "some",
    "something",
    "that",
    "the",
    "their",
    "them",
    "these",
    "third",
    "this",
    "those",
    "what",
    "which",
    "your",
];
/// What people say after a name.
const AFTER_A_NAME: &[&str] = &[
    "app",
    "application",
    "now",
    "please",
    "program",
    "thank",
    "thanks",
    "window",
    "you",
];
/// Marks that speech-to-text puts around a word.
const QUOTES: [char; 7] = ['\'', '‘', '’', '“', '”', '«', '»'];

/// What was said, as far as Sky-Dev acts on it.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// No words, or none that mean anything.
    Nothing,
    Stop,
    Pause,
    Continue,
    /// Anything else, in the speaker's own words.
    Request {
        text: String,
        /// The words that carry meaning. In a command that is every one of
        /// them: "copy that" is not said in passing.
        words: usize,
        /// The one step these words stand for, if they are a command such as
        /// "scroll down" and nothing else. It needs no plan.
        step: Option<Step>,
    },
}

/// Why something that was said is not acted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// There is nothing to do with it.
    Nothing,
    /// A word in passing does not start anything.
    TooShort,
    /// A task changes only when the talk key says the words are for Sky-Dev.
    NeedsKey,
}

/// What Sky-Dev does about something that was said.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Stop,
    Pause,
    Resume,
    /// Starts a task.
    Start(String),
    /// Takes one step, at once and without a plan.
    Take(Step),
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
            Self::Take(_) => "instant",
            Self::Tell(_) => "tell",
            Self::Ignore(_) => "nothing",
        }
    }
}

/// One word of what was said.
struct Word<'a> {
    /// As it was written down, for names.
    said: &'a str,
    /// In lower case and without marks, for telling what it means.
    plain: String,
}

fn words(text: &str) -> Vec<Word<'_>> {
    text.split(ends_a_word)
        .filter_map(|piece| {
            // Marks inside a word stay with it: in many scripts they are part
            // of how the word is written.
            let plain: String = piece
                .chars()
                .filter(|character| character.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            (!plain.is_empty()).then(|| Word {
                said: piece.trim_matches(QUOTES),
                plain,
            })
        })
        .collect()
}

/// Reads the text that speech-to-text made of an utterance. `mac` says which
/// keys the same words stand for.
pub fn understand(text: &str, mac: bool) -> Said {
    let all = words(text);
    // Each with its place among all the words.
    let core: Vec<(usize, &str)> = all
        .iter()
        .map(|word| word.plain.as_str())
        .enumerate()
        .filter(|(_, word)| !FILLERS.contains(word))
        .collect();
    let plain: Vec<&str> = core.iter().map(|(_, word)| *word).collect();
    let Some(first) = plain.first() else {
        return Said::Nothing;
    };
    if SUBTITLES.contains(&plain.as_slice()) {
        return Said::Nothing;
    }
    if all.len() <= LONGEST_COMMAND {
        // "Stop, stop!" is still one command.
        let command = if plain.iter().all(|word| word == first) {
            &plain[..1]
        } else {
            &plain[..]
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
    let step = step(&all, &core, mac).map(|action| Step {
        action,
        purpose: PURPOSE.to_owned(),
    });
    Said::Request {
        text: text.trim().to_owned(),
        words: if step.is_some() {
            all.len()
        } else {
            plain.len()
        },
        step,
    }
}

/// The one step that the words ask for, if they are a command from start to
/// end. "Scroll down and open the first link" is not: that takes a plan.
fn step(all: &[Word<'_>], core: &[(usize, &str)], mac: bool) -> Option<sky_core::Action> {
    let plain: Vec<&str> = core.iter().map(|(_, word)| *word).collect();
    // Everything that was said after the first `count` words of the command.
    let after = |count: usize| {
        let start = core
            .get(count - 1)
            .map_or(all.len(), |(place, _)| place + 1);
        &all[start..]
    };
    let shortcut = |windows, on_a_mac| keys(if mac { on_a_mac } else { windows });
    match plain.as_slice() {
        ["scroll" | "go", "to", "top"] | ["scroll" | "go", "to", "top", "of", "page"] => {
            shortcut("ctrl+home", "cmd+up")
        }
        ["scroll" | "go", "to", "bottom" | "end"]
        | ["scroll" | "go", "to", "bottom" | "end", "of", "page"] => {
            shortcut("ctrl+end", "cmd+down")
        }
        ["scroll", direction, amount @ ..] => scroll(direction, amount),
        ["page", "up"] => keys("pageup"),
        ["page", "down"] => keys("pagedown"),
        ["copy"] => shortcut("ctrl+c", "cmd+c"),
        ["paste"] => shortcut("ctrl+v", "cmd+v"),
        ["cut"] => shortcut("ctrl+x", "cmd+x"),
        ["undo"] => shortcut("ctrl+z", "cmd+z"),
        ["redo"] => shortcut("ctrl+y", "cmd+shift+z"),
        ["select", "all" | "everything"] => shortcut("ctrl+a", "cmd+a"),
        ["save"] | ["save", "file"] => shortcut("ctrl+s", "cmd+s"),
        ["find"] => shortcut("ctrl+f", "cmd+f"),
        ["new", "tab"] | ["open", "new", "tab"] | ["open", "a", "new", "tab"] => {
            shortcut("ctrl+t", "cmd+t")
        }
        ["close", "tab"] => shortcut("ctrl+w", "cmd+w"),
        ["next", "tab"] => keys("ctrl+tab"),
        ["previous", "tab"] => keys("ctrl+shift+tab"),
        ["refresh" | "reload"] | ["refresh" | "reload", "page"] => shortcut("f5", "cmd+r"),
        ["zoom", "in"] => shortcut("ctrl+plus", "cmd+plus"),
        ["zoom", "out"] => shortcut("ctrl+-", "cmd+-"),
        ["go", "back"] => shortcut("alt+left", "cmd+["),
        ["go", "forward"] => shortcut("alt+right", "cmd+]"),
        ["close", "window"] => shortcut("alt+f4", "cmd+w"),
        ["press" | "hit", spoken @ ..] => pressed(spoken),
        ["open" | "launch", ..] => name(after(1), LONGEST_APP_NAME).map(sky_core::Action::OpenApp),
        ["switch", "to", ..] => {
            name(after(2), LONGEST_WINDOW_NAME).map(sky_core::Action::FocusWindow)
        }
        _ => None,
    }
}

/// `written` is how a model would write the same keys.
fn keys(written: &str) -> Option<sky_core::Action> {
    Some(sky_core::Action::PressKeys {
        keys: parse_keys(written).ok()?,
        written: written.to_owned(),
    })
}

/// Turns the wheel where the pointer is.
fn scroll(direction: &str, amount: &[&str]) -> Option<sky_core::Action> {
    let direction = match direction {
        "up" => Direction::Up,
        "down" => Direction::Down,
        "left" => Direction::Left,
        "right" => Direction::Right,
        _ => return None,
    };
    let steps = match amount {
        [] => SCROLL,
        ["a", "bit" | "little"] | ["a", "little", "bit"] => SCROLL_A_BIT,
        ["a", "lot"] => SCROLL_A_LOT,
        _ => return None,
    };
    Some(sky_core::Action::Scroll {
        place: None,
        direction,
        steps,
    })
}

/// The keys named after "press". "Press OK" and "press the Save button" name
/// something to click instead, and a lone "x" may be either: those are left
/// to a plan.
fn pressed(spoken: &[&str]) -> Option<sky_core::Action> {
    let mut names: Vec<String> = Vec::new();
    // Someone said that a single character is a key.
    let mut spelled = false;
    let mut rest = spoken;
    while let [word, others @ ..] = rest {
        rest = others;
        let name = match (*word, others) {
            ("key" | "keys" | "letter" | "number", _) => {
                spelled = true;
                continue;
            }
            // "Control plus C", "the down arrow".
            ("arrow" | "and", _) | ("plus", [_, ..]) => continue,
            ("page", [to @ ("up" | "down"), others @ ..]) => {
                rest = others;
                format!("page{to}")
            }
            ("space", ["bar", others @ ..]) => {
                rest = others;
                "space".to_owned()
            }
            ("f", [number, others @ ..]) if number.parse::<u8>().is_ok() => {
                rest = others;
                format!("f{number}")
            }
            ("control", _) => "ctrl".to_owned(),
            ("command", _) => "cmd".to_owned(),
            ("option", _) => "alt".to_owned(),
            ("windows", _) => "win".to_owned(),
            ("escape", _) => "esc".to_owned(),
            ("return", _) => "enter".to_owned(),
            ("spacebar", _) => "space".to_owned(),
            ("minus" | "dash" | "hyphen", _) => "-".to_owned(),
            ("equals", _) => "=".to_owned(),
            (other, _) => other.to_owned(),
        };
        names.push(name);
    }
    let written = names.join("+");
    let keys = parse_keys(&written).ok()?;
    let (last, held) = keys.split_last()?;
    let alone = held.is_empty() && matches!(last, Key::Char(_));
    if keys.len() > MOST_KEYS || !held.iter().all(|key| key.is_modifier()) || (alone && !spelled) {
        return None;
    }
    Some(sky_core::Action::PressKeys { keys, written })
}

/// A name as it was said, if these words are one.
fn name(words: &[Word<'_>], longest: usize) -> Option<String> {
    let mut words = words;
    while let [others @ .., last] = words
        && AFTER_A_NAME.contains(&last.plain.as_str())
    {
        words = others;
    }
    let first = words.first()?;
    if POINTERS.contains(&first.plain.as_str()) || words.len() > longest {
        return None;
    }
    let name: Vec<&str> = words.iter().map(|word| word.said).collect();
    Some(name.join(" "))
}

/// Decides what to do. `held` says the talk key was down, so the words were
/// meant for Sky-Dev.
pub fn decide(situation: Situation, said: Said, held: bool) -> Action {
    use Situation::{Idle, Paused, Stepping, Working};
    match (situation, said) {
        (_, Said::Nothing) => Action::Ignore(Why::Nothing),
        // There is nothing to stop, pause or continue. A step that was said
        // is over before it could be paused.
        (Idle, Said::Stop | Said::Pause | Said::Continue)
        | (Stepping, Said::Pause | Said::Continue) => Action::Ignore(Why::Nothing),
        (Working | Paused | Stepping, Said::Stop) => Action::Stop,
        (Working, Said::Pause) => Action::Pause,
        (Paused, Said::Continue) => Action::Resume,
        // It is so already.
        (Paused, Said::Pause) | (Working, Said::Continue) => Action::Ignore(Why::Nothing),
        // A step that was said is over in a moment, and the next thing waits
        // for that.
        (Idle | Stepping, Said::Request { text, words, step }) => {
            if !(held || words >= LEAST_WORDS) {
                Action::Ignore(Why::TooShort)
            } else if let Some(step) = step {
                Action::Take(step)
            } else {
                Action::Start(text)
            }
        }
        (Working | Paused, Said::Request { text, .. }) => {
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
            step: None,
        }
    }

    /// What a command stands for, on Windows and on a Mac.
    fn command(text: &str) -> [Option<sky_core::Action>; 2] {
        [false, true].map(|mac| match understand(text, mac) {
            Said::Request {
                step: Some(step), ..
            } => {
                assert_eq!(step.purpose, PURPOSE, "{text}");
                Some(step.action)
            }
            _ => None,
        })
    }

    fn press(written: &str) -> sky_core::Action {
        keys(written).unwrap()
    }

    fn wheel(direction: Direction, steps: u8) -> sky_core::Action {
        sky_core::Action::Scroll {
            place: None,
            direction,
            steps,
        }
    }

    fn open(name: &str) -> sky_core::Action {
        sky_core::Action::OpenApp(name.to_owned())
    }

    fn switch_to(name: &str) -> sky_core::Action {
        sky_core::Action::FocusWindow(name.to_owned())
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
            for mac in [false, true] {
                assert_eq!(understand(text, mac), said, "{text}");
            }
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
            // Nobody said these.
            "Thanks for watching!",
            "Thank you so much for watching.",
            "Subtitles by the Amara.org community",
        ] {
            assert_eq!(understand(text, false), Said::Nothing, "{text}");
        }
    }

    #[test]
    fn everything_else_is_a_request_in_the_speakers_words() {
        for (text, words) in [
            ("Open the calculator.", 2),
            ("Thanks for watching my dog.", 4),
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
            for mac in [false, true] {
                assert_eq!(understand(text, mac), request(text.trim(), words), "{text}");
            }
        }
    }

    #[test]
    fn some_words_name_one_step_that_is_the_same_everywhere() {
        use Direction::{Down, Left, Right, Up};
        for (text, action) in [
            ("Scroll down.", wheel(Down, 5)),
            ("Please scroll up.", wheel(Up, 5)),
            ("scroll left", wheel(Left, 5)),
            ("Scroll right", wheel(Right, 5)),
            ("Scroll up a bit.", wheel(Up, 2)),
            ("Scroll down a little.", wheel(Down, 2)),
            ("Scroll down a little bit.", wheel(Down, 2)),
            ("Scroll down a lot!", wheel(Down, 10)),
            ("Page down.", press("pagedown")),
            ("page up", press("pageup")),
            ("Next tab.", press("ctrl+tab")),
            ("Previous tab", press("ctrl+shift+tab")),
            ("Press Enter.", press("enter")),
            ("Hit escape", press("esc")),
            ("Press the Tab key.", press("tab")),
            ("Press Ctrl+C.", press("ctrl+c")),
            ("Press control shift T", press("ctrl+shift+t")),
            ("Press Control plus Shift plus T.", press("ctrl+shift+t")),
            ("Press Alt-F4.", press("alt+f4")),
            ("press command space", press("cmd+space")),
            ("Press the down arrow.", press("down")),
            ("Press page down", press("pagedown")),
            ("Press F5.", press("f5")),
            ("press f 11", press("f11")),
            ("Press the A key.", press("a")),
            ("Press the letter Q", press("q")),
            ("press control plus", press("ctrl+plus")),
            ("Press control minus.", press("ctrl+-")),
            ("Press the space bar", press("space")),
            ("Press Windows.", press("win")),
            ("Press shift and tab", press("shift+tab")),
            ("Open Notepad.", open("Notepad")),
            (" Open Notepad ", open("Notepad")),
            ("Launch Visual Studio Code", open("Visual Studio Code")),
            // Every word of a name counts, also the ones that mean nothing
            // elsewhere.
            (
                "Hey Sky-Dev, open Task Manager please.",
                open("Task Manager"),
            ),
            ("Can you open “Paint” now? Thank you!", open("Paint")),
            ("open calculator app", open("calculator")),
            ("Switch to Chrome.", switch_to("Chrome")),
            (
                "Switch to Visual Studio Code window",
                switch_to("Visual Studio Code"),
            ),
        ] {
            let same = Some(action);
            assert_eq!(command(text), [same.clone(), same], "{text}");
        }
    }

    #[test]
    fn some_words_name_one_step_with_each_systems_own_keys() {
        for (text, windows, mac) in [
            ("Copy.", "ctrl+c", "cmd+c"),
            ("Copy that.", "ctrl+c", "cmd+c"),
            ("Paste.", "ctrl+v", "cmd+v"),
            ("Cut it", "ctrl+x", "cmd+x"),
            ("Undo.", "ctrl+z", "cmd+z"),
            ("Undo that, please.", "ctrl+z", "cmd+z"),
            ("Redo", "ctrl+y", "cmd+shift+z"),
            ("Select all.", "ctrl+a", "cmd+a"),
            ("select everything", "ctrl+a", "cmd+a"),
            ("Save.", "ctrl+s", "cmd+s"),
            ("Save the file.", "ctrl+s", "cmd+s"),
            ("Find", "ctrl+f", "cmd+f"),
            ("New tab.", "ctrl+t", "cmd+t"),
            ("Open a new tab.", "ctrl+t", "cmd+t"),
            ("Open new tab", "ctrl+t", "cmd+t"),
            ("Close the tab.", "ctrl+w", "cmd+w"),
            ("Close this tab", "ctrl+w", "cmd+w"),
            ("Refresh.", "f5", "cmd+r"),
            ("Reload the page.", "f5", "cmd+r"),
            ("Zoom in.", "ctrl+plus", "cmd+plus"),
            ("Zoom out", "ctrl+-", "cmd+-"),
            ("Go back.", "alt+left", "cmd+["),
            ("Go forward", "alt+right", "cmd+]"),
            ("Close the window.", "alt+f4", "cmd+w"),
            ("Scroll to the top.", "ctrl+home", "cmd+up"),
            ("Go to the top of the page", "ctrl+home", "cmd+up"),
            ("Scroll to the bottom", "ctrl+end", "cmd+down"),
            ("Go to the end of the page.", "ctrl+end", "cmd+down"),
        ] {
            assert_eq!(
                command(text),
                [Some(press(windows)), Some(press(mac))],
                "{text}"
            );
        }
    }

    #[test]
    fn what_takes_a_look_or_a_plan_is_not_one_step() {
        for text in [
            "Scroll down and click the first link.",
            "Scroll down slowly.",
            "Scroll.",
            "Scroll to the comments.",
            // These point at something on the screen.
            "Open the first link.",
            "Open the calculator.",
            "Open my documents.",
            "Open a new window.",
            "Open it.",
            "Open.",
            "Open, please.",
            "Open Notepad and type hello.",
            "Switch to the other window.",
            "Switch to.",
            // These name something to click.
            "Press OK.",
            "Press the Save button.",
            "Press play.",
            // A key, or the button that closes something?
            "Press X.",
            "Press enter twice.",
            "Press enter control.",
            "Press control alt shift windows X.",
            "Press.",
            "Find the email from John.",
            "Save as PDF.",
            "Copy the first paragraph.",
            "Close the app.",
            "Close.",
            "Go back to the inbox.",
            "Zoom in on the map.",
            "Select all the files.",
            // Where it would go, and what exactly, takes more than a rule.
            "Type hello world.",
        ] {
            assert_eq!(command(text), [None, None], "{text}");
        }
    }

    #[test]
    fn in_a_command_every_word_counts() {
        for (text, words) in [
            ("Copy.", 1),
            ("Copy that.", 2),
            ("Sky-Dev, undo.", 3),
            ("Scroll down.", 2),
            ("Open the calculator.", 2),
        ] {
            let Said::Request { words: counted, .. } = understand(text, false) else {
                panic!("{text} is a request");
            };
            assert_eq!(counted, words, "{text}");
        }
    }

    #[test]
    fn what_is_done_depends_on_the_task() {
        use Situation::{Idle, Paused, Stepping, Working};
        let nothing = Action::Ignore(Why::Nothing);
        let open = || request("Open the mail", 2);
        let hello = || request("Hello", 1);
        let said = |text: &str| understand(text, false);
        let step = |text: &str| match said(text) {
            Said::Request {
                step: Some(step), ..
            } => Action::Take(step),
            _ => panic!("{text} is a command"),
        };
        let start = |text: &str| Action::Start(text.to_owned());
        let tell = |text: &str| Action::Tell(text.to_owned());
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
            (Idle, open(), false, start("Open the mail")),
            (Idle, open(), true, start("Open the mail")),
            (Idle, hello(), false, Action::Ignore(Why::TooShort)),
            (Idle, hello(), true, start("Hello")),
            // What the room says does not change a task.
            (Working, open(), false, Action::Ignore(Why::NeedsKey)),
            (Paused, open(), false, Action::Ignore(Why::NeedsKey)),
            (Working, open(), true, tell("Open the mail")),
            (Paused, open(), true, tell("Open the mail")),
            // One step is taken at once.
            (Idle, said("Scroll down"), false, step("Scroll down")),
            (Idle, said("Scroll down"), true, step("Scroll down")),
            (Idle, said("Copy that"), false, step("Copy that")),
            // A single word may have been said to someone else.
            (Idle, said("Copy"), false, Action::Ignore(Why::TooShort)),
            (Idle, said("Copy"), true, step("Copy")),
            // During a task it is a change to that task, like anything else.
            (
                Working,
                said("Scroll down"),
                false,
                Action::Ignore(Why::NeedsKey),
            ),
            (Working, said("Scroll down"), true, tell("Scroll down")),
            // A step that was said is over in a moment. It can be stopped
            // while it waits for an answer, and what comes next is not lost.
            (Stepping, Said::Stop, false, Action::Stop),
            (Stepping, Said::Pause, false, nothing.clone()),
            (Stepping, Said::Continue, true, nothing.clone()),
            (Stepping, said("Scroll down"), false, step("Scroll down")),
            (Stepping, open(), false, start("Open the mail")),
            (Stepping, hello(), false, Action::Ignore(Why::TooShort)),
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
            Action::Take(Step {
                action: open(secret),
                purpose: PURPOSE.to_owned(),
            }),
        ] {
            assert!(!action.name().contains("bank"));
        }
    }
}
