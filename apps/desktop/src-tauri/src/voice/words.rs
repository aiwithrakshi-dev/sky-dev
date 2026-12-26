//! What spoken words mean. A few of them act by themselves, and some name one
//! step that needs no plan. Everything else is a request, and a request needs
//! more care: a microphone also hears the people and the screens around it.

use sky_core::{ClickKind, Direction, Place, Step};
use sky_platform::{Key, parse_keys};

use crate::{agent::Situation, preferences::ModeName};

/// Begins a request of someone who would rather not do it themselves.
pub const DO_IT: &str = "Do it for me:";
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
/// What people say after "click" when they mean where the pointer is.
const AFTER_A_CLICK: &[&str] = &[
    "here", "it", "now", "please", "thank", "thanks", "that", "there", "this", "you",
];
/// Words that begin the name of a place, if one of the [`POINTERS`] follows.
/// "Type hello in the search box" says where, and that takes a look.
const PLACES: &[&str] = &[
    "above", "after", "at", "before", "below", "beside", "in", "inside", "into", "on", "under",
];
/// What people do after typing. "Type hello and press Enter" is two steps.
const NEXT_STEPS: &[&str] = &[
    "choose", "click", "close", "enter", "go", "hit", "open", "press", "save", "search", "select",
    "send", "submit",
];
/// Whoever begins like this wants to be shown something, and not to have it
/// done. In lower case, without marks and without the [`FILLERS`].
const ASKS_TO_BE_SHOWN: &[&[&str]] = &[
    &["show", "me", "how"],
    &["show", "how"],
    &["teach", "me"],
    &["guide", "me"],
    &["walk", "me", "through"],
    &["explain"],
    &["how", "do", "i"],
    &["how", "do", "we"],
    &["how", "can", "i"],
    &["how", "can", "we"],
    &["how", "to"],
    &["how", "does"],
];
/// The same for these, if what they are about is on the screen. "What is the
/// weather" is a question for the web. When in doubt it is no guide: Control can
/// point at something as well, but a guide cannot open anything.
const ASKS_ABOUT: &[&[&str]] = &[
    &["what", "is"],
    &["whats"],
    &["what", "are"],
    &["what", "does"],
    &["what", "do"],
    &["where", "is"],
    &["wheres"],
    &["where", "are"],
    &["where", "do", "i"],
    &["where", "can", "i"],
];
/// Words for something that is only ever on a screen.
const ON_THE_SCREEN: &[&str] = &[
    "button", "buttons", "checkbox", "click", "dialog", "icon", "icons", "menu", "popup",
    "setting", "settings", "tab", "tabs", "toolbar",
];
const THIS: &[&str] = &["this", "that", "these", "those"];
/// Words that may follow "this" if it means something on the screen. "This
/// week" and "that restaurant" are not on it.
const AFTER_THIS: &[&str] = &[
    "about",
    "app",
    "arrow",
    "bar",
    "box",
    "called",
    "chart",
    "color",
    "colour",
    "column",
    "do",
    "does",
    "error",
    "field",
    "file",
    "folder",
    "for",
    "from",
    "here",
    "image",
    "key",
    "line",
    "link",
    "list",
    "mean",
    "means",
    "message",
    "notification",
    "number",
    "numbers",
    "one",
    "option",
    "options",
    "page",
    "panel",
    "part",
    "picture",
    "program",
    "row",
    "say",
    "says",
    "screen",
    "section",
    "sign",
    "site",
    "symbol",
    "table",
    "text",
    "thing",
    "things",
    "value",
    "warning",
    "website",
    "window",
    "word",
    "words",
];
/// "Here" is where they work, for someone who begins like this. Others may mean
/// their town.
const ASKS_ABOUT_HERE: &[&[&str]] = &[
    &["what", "do", "i"],
    &["what", "does", "it"],
    &["where", "do", "i"],
];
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
/// How a sentence ends that is no question, also in Hindi and Chinese.
const FULL_STOPS: [char; 3] = ['.', '।', '。'];
/// How any sentence ends.
const ENDS: [char; 5] = ['.', '!', '?', '।', '。'];

/// What is going on while something is said. The same words mean different
/// things then.
#[derive(Debug, Clone, Default)]
pub struct Now {
    /// The same words stand for other keys on a Mac.
    pub mac: bool,
    /// Guide has shown a step, and waits until the user has done it.
    pub guides: bool,
    /// Something is drawn on the screen.
    pub drawn: bool,
    /// The last command, if it was a moment ago.
    pub last: Option<Step>,
}

/// What was said, as far as Sky-Dev acts on it.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// No words, or none that mean anything.
    Nothing,
    Stop,
    Pause,
    Continue,
    /// The user has done what Guide showed them.
    Next,
    /// The user wants to hear or see that step again.
    Repeat,
    /// The user does not find it, or does not manage it.
    Help,
    /// What is drawn on the screen shall go away.
    Clear,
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
    /// Someone else in the room may say "click it", and the pointer is always
    /// on something.
    ClickNeedsKey,
    /// A guide waits until the user is back from another app. It would have to
    /// look at that one.
    Elsewhere,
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
    /// Goes on to the next step that Guide shows.
    Next,
    /// Shows and says the step again.
    Repeat,
    /// Has the step explained in another way.
    Help,
    /// Wipes the drawings off the screen.
    Clear,
    Ignore(Why),
}

impl Action {
    /// The same for someone who is in another app and has not held the talk key
    /// down. A guide would look at that app to go on, and the word may have
    /// come from a video.
    #[must_use]
    pub fn heard_elsewhere(self) -> Self {
        match self {
            Self::Next | Self::Help => Self::Ignore(Why::Elsewhere),
            action => action,
        }
    }

    /// The same while Sky-Dev waits for an answer from someone who holds the talk
    /// key down. "Okay" and "go ahead" mean nothing at other times.
    #[must_use]
    pub fn answering(self, text: &str) -> Self {
        match self {
            Self::Stop | Self::Pause => self,
            _ if !is_noise(text) => Self::Tell(text.trim().to_owned()),
            action => action,
        }
    }

    /// For the log, where the words themselves do not belong.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Start(_) => "start",
            Self::Take(_) => "instant",
            Self::Tell(_) => "tell",
            Self::Next => "next",
            Self::Repeat => "repeat",
            Self::Help => "help",
            Self::Clear => "clear",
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
    /// Everything from here on, as it was written down.
    from_here: &'a str,
}

fn words(text: &str) -> Vec<Word<'_>> {
    let mut rest = text;
    text.split_inclusive(ends_a_word)
        .filter_map(|piece| {
            let from_here = rest;
            rest = rest.strip_prefix(piece).unwrap_or_default();
            // Marks inside a word stay with it: in many scripts they are part
            // of how the word is written.
            let plain: String = piece
                .chars()
                .filter(|character| character.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            (!plain.is_empty()).then(|| Word {
                said: piece.trim_end_matches(ends_a_word).trim_matches(QUOTES),
                plain,
                from_here,
            })
        })
        .collect()
}

/// Whether speech-to-text may have made this out of nothing. An answer is taken
/// word for word, so this must not be one.
fn is_noise(text: &str) -> bool {
    let all = words(text);
    let is_thanks = |word: &str| ["thank", "thanks", "you"].contains(&word);
    let core: Vec<&str> = all
        .iter()
        .map(|word| word.plain.as_str())
        .filter(|word| !FILLERS.contains(word))
        .collect();
    all.iter().all(|word| is_thanks(&word.plain)) || SUBTITLES.contains(&core.as_slice())
}

/// Reads the text that speech-to-text made of an utterance.
pub fn understand(text: &str, now: &Now) -> Said {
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
    // That is what the button is called. It means the same if they are gone.
    if let ["clear" | "remove" | "hide" | "erase", "mark" | "marks"]
    | [
        "clear" | "remove" | "hide" | "erase",
        "all" | "my" | "these" | "those" | "your",
        "marks",
    ] = plain.as_slice()
    {
        return Said::Clear;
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
                return if now.guides {
                    Said::Next
                } else {
                    Said::Continue
                };
            }
            ["next" | "done" | "finished" | "ready" | "did"]
            | ["next", "step"]
            | ["what" | "whats", "next"]
            | ["i", "did"]
            | [
                "im" | "its" | "thats" | "all",
                "done" | "finished" | "ready",
            ] if now.guides => return Said::Next,
            ["again" | "repeat"] | ["say" | "show", "again"] | ["once", "more"] if now.guides => {
                return Said::Repeat;
            }
            ["help"] | ["help" | "need", "me" | "help"] | ["i", "need", "help"] if now.guides => {
                return Said::Help;
            }
            ["clear"]
            | [
                "clear" | "remove" | "hide" | "erase",
                "notes" | "drawing" | "drawings" | "screen" | "everything",
            ] if now.drawn => return Said::Clear,
            ["again" | "repeat"] | ["do", "again"] | ["once", "more"] => {
                if let Some(last) = &now.last {
                    return Said::Request {
                        text: text.trim().to_owned(),
                        // Right after "scroll down", a single word is meant for
                        // Sky-Dev. Typing something twice by mistake is worse.
                        words: if only_moves(&last.action) {
                            LEAST_WORDS
                        } else {
                            1
                        },
                        step: Some(last.clone()),
                    };
                }
            }
            _ => {}
        }
    }
    let step = step(&all, &core, now.mac).map(|action| Step {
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

/// Whether a step only shows another part of something. It can be taken again
/// and again without harm.
fn only_moves(action: &sky_core::Action) -> bool {
    match action {
        sky_core::Action::Scroll { .. } => true,
        sky_core::Action::PressKeys { written, .. } => {
            ["pageup", "pagedown", "ctrl+tab", "ctrl+shift+tab"].contains(&written.as_str())
        }
        _ => false,
    }
}

/// How to work on a request. The one the bar is set to, unless the user asks
/// to be shown something: then doing it for them is not what they want.
pub fn mode_for(text: &str, chosen: ModeName) -> ModeName {
    let acts = [ModeName::Control, ModeName::Background].contains(&chosen);
    if text.starts_with(DO_IT) {
        return if chosen == ModeName::Guide {
            ModeName::Control
        } else {
            chosen
        };
    }
    if acts && asks_to_be_shown(text) {
        ModeName::Guide
    } else {
        chosen
    }
}

fn asks_to_be_shown(text: &str) -> bool {
    let all = words(text);
    let plain: Vec<&str> = all.iter().map(|word| word.plain.as_str()).collect();
    // "Can you please show me how": only what comes before counts for nothing.
    let start = plain
        .iter()
        .position(|word| !FILLERS.contains(word))
        .unwrap_or(plain.len());
    let request = plain.get(start..).unwrap_or_default();
    let begins = |list: &[&[&str]]| list.iter().any(|words| request.starts_with(words));
    // "Explain to Ana why" is about a letter.
    let is_for_someone_else = request.get(1) == Some(&"to") && request.first() == Some(&"explain");
    (begins(ASKS_TO_BE_SHOWN) && !is_for_someone_else)
        || (begins(ASKS_ABOUT) && is_about_the_screen(request))
        || (begins(ASKS_ABOUT_HERE) && request.ends_with(&["here"]))
}

fn is_about_the_screen(question: &[&str]) -> bool {
    question.iter().enumerate().any(|(place, word)| {
        let rest = question.get(place + 1..).unwrap_or_default();
        // "What is this, please?"
        let is_last = rest.iter().all(|word| FILLERS.contains(word));
        let goes_on = rest.first().is_some_and(|next| AFTER_THIS.contains(next));
        ON_THE_SCREEN.contains(word) || (THIS.contains(word) && (is_last || goes_on))
    })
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
        ["click", ..] => click(ClickKind::Single, after(1)),
        ["left", "click", ..] => click(ClickKind::Single, after(2)),
        ["double", "click", ..] => click(ClickKind::Double, after(2)),
        ["right", "click", ..] => click(ClickKind::Right, after(2)),
        ["type", ..] => typed(after(1)).map(sky_core::Action::TypeText),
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

/// Where the pointer is. That is the one place that needs no look. Any other
/// word names something to click, also one that means nothing elsewhere, as in
/// "click OK".
fn click(kind: ClickKind, rest: &[Word<'_>]) -> Option<sky_core::Action> {
    rest.iter()
        .all(|word| AFTER_A_CLICK.contains(&word.plain.as_str()))
        .then_some(sky_core::Action::Click {
            kind,
            place: Place::Pointer,
        })
}

/// What to type, if these words are all of it. "Type my name" only describes
/// it, "type hello in the search box" says where, and "type hello and press
/// Enter" goes on. Those are left to a plan.
fn typed(words: &[Word<'_>]) -> Option<String> {
    let says_more = |pair: &[Word<'_>]| match pair {
        [one, two] => {
            let (one, two) = (one.plain.as_str(), two.plain.as_str());
            (PLACES.contains(&one) && POINTERS.contains(&two))
                || (one == "and" && NEXT_STEPS.contains(&two))
        }
        _ => false,
    };
    let first = words.first()?;
    if POINTERS.contains(&first.plain.as_str())
        || words.iter().any(|word| word.plain == "then")
        || words.windows(2).any(says_more)
    {
        return None;
    }
    // Never a line break, which would press Enter.
    let written: Vec<&str> = first.from_here.split_whitespace().collect();
    let around = |character| character == '"' || QUOTES.contains(&character);
    let text = written.join(" ");
    let text = text.trim_matches(around);
    // Speech-to-text ends everything with a full stop, also what is no
    // sentence. After several sentences it belongs there.
    let several = written
        .iter()
        .rev()
        .skip(1)
        .any(|word| word.ends_with(ENDS));
    let text = if several {
        text
    } else {
        text.strip_suffix(FULL_STOPS).unwrap_or(text)
    };
    let text = text.trim_matches(around);
    (!text.is_empty()).then(|| text.to_owned())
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
        // These are only understood when there is something to do about them.
        (_, Said::Next) => Action::Next,
        (_, Said::Repeat) => Action::Repeat,
        (_, Said::Help) => Action::Help,
        (_, Said::Clear) => Action::Clear,
        // There is nothing to stop, pause or continue. A step that was said
        // is over before it could be paused.
        (Idle, Said::Stop | Said::Pause | Said::Continue)
        | (Stepping, Said::Pause | Said::Continue) => Action::Ignore(Why::Nothing),
        (Working | Paused | Stepping, Said::Stop) => Action::Stop,
        // It may be paused only because the mouse was moved. Now they mean it.
        (Working | Paused, Said::Pause) => Action::Pause,
        (Paused, Said::Continue) => Action::Resume,
        // It does so already.
        (Working, Said::Continue) => Action::Ignore(Why::Nothing),
        // A step that was said is over in a moment, and the next thing waits
        // for that.
        (Idle | Stepping, Said::Request { text, words, step }) => {
            let clicks = step
                .as_ref()
                .is_some_and(|step| matches!(step.action, sky_core::Action::Click { .. }));
            if clicks && !held {
                Action::Ignore(Why::ClickNeedsKey)
            } else if !(held || words >= LEAST_WORDS) {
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

    fn on(mac: bool) -> Now {
        Now {
            mac,
            ..Now::default()
        }
    }

    /// What a command stands for, on Windows and on a Mac.
    fn command(text: &str) -> [Option<sky_core::Action>; 2] {
        [false, true].map(|mac| match understand(text, &on(mac)) {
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
                assert_eq!(understand(text, &on(mac)), said, "{text}");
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
            assert_eq!(understand(text, &on(false)), Said::Nothing, "{text}");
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
                assert_eq!(
                    understand(text, &on(mac)),
                    request(text.trim(), words),
                    "{text}"
                );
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
    fn a_click_happens_where_the_pointer_is() {
        for (text, kind) in [
            ("Click.", ClickKind::Single),
            ("Click here!", ClickKind::Single),
            ("Now click it.", ClickKind::Single),
            ("Okay, click this please.", ClickKind::Single),
            ("Left click", ClickKind::Single),
            ("Double-click.", ClickKind::Double),
            ("Double click that, please.", ClickKind::Double),
            ("Right click.", ClickKind::Right),
            ("Right-click here", ClickKind::Right),
        ] {
            let same = Some(sky_core::Action::Click {
                kind,
                place: Place::Pointer,
            });
            assert_eq!(command(text), [same.clone(), same], "{text}");
        }
    }

    #[test]
    fn what_is_dictated_is_typed_as_it_was_said() {
        for (text, typed) in [
            ("Type hello world.", "hello world"),
            ("Type Hello World", "Hello World"),
            ("type: 42", "42"),
            ("Type 3.5.", "3.5"),
            ("Please type example.com.", "example.com"),
            ("Type “good morning”.", "good morning"),
            ("Type \"good morning.\"", "good morning"),
            ("Type call me back please.", "call me back please"),
            ("Type how are you?", "how are you?"),
            (
                "Type Dear Ana, I'll be late. See you at 5.",
                "Dear Ana, I'll be late. See you at 5.",
            ),
            ("Type salt and pepper.", "salt and pepper"),
            ("Type ನಮಸ್ಕಾರ.", "ನಮಸ್ಕಾರ"),
            ("Type नमस्ते।", "नमस्ते"),
            // A line break would press Enter.
            ("Type one\ntwo\n", "one two"),
        ] {
            let same = Some(sky_core::Action::TypeText(typed.to_owned()));
            assert_eq!(command(text), [same.clone(), same], "{text}");
        }
    }

    #[test]
    fn again_means_the_last_command() {
        let last = Step {
            action: wheel(Direction::Down, 5),
            purpose: PURPOSE.to_owned(),
        };
        let now = Now {
            last: Some(last.clone()),
            ..Now::default()
        };
        for text in [
            "Again.",
            "again!",
            "Do that again.",
            "Once more, please.",
            "Repeat.",
        ] {
            let said = understand(text, &now);
            assert_eq!(
                said,
                Said::Request {
                    text: text.to_owned(),
                    words: LEAST_WORDS,
                    step: Some(last.clone()),
                },
                "{text}"
            );
            // Also without the talk key: it follows a command.
            assert_eq!(
                decide(Situation::Idle, said, false),
                Action::Take(last.clone()),
                "{text}"
            );
        }
        // Inside a sentence it is not a command.
        for text in ["Open the mail again.", "Not again, please."] {
            assert!(
                matches!(understand(text, &now), Said::Request { step: None, .. }),
                "{text}"
            );
        }
    }

    #[test]
    fn guide_and_drawings_have_words_of_their_own() {
        let guides = Now {
            guides: true,
            ..Now::default()
        };
        let drawn = Now {
            drawn: true,
            ..Now::default()
        };
        for (now, text, said) in [
            (&guides, "Next.", Said::Next),
            (&guides, "Next step, please.", Said::Next),
            (&guides, "Done!", Said::Next),
            (&guides, "I'm done.", Said::Next),
            (&guides, "I did it.", Said::Next),
            (&guides, "Okay, what's next?", Said::Next),
            // There is nothing to continue but the next step.
            (&guides, "Go on.", Said::Next),
            (&guides, "Again.", Said::Repeat),
            (&guides, "Say that again.", Said::Repeat),
            (&guides, "Help!", Said::Help),
            (&guides, "I need help.", Said::Help),
            (&guides, "Can you help me?", Said::Help),
            (&guides, "Stop.", Said::Stop),
            (&guides, "Wait.", Said::Pause),
            // Whoever says this has only heard the step, and not done it yet.
            (&guides, "Okay.", Said::Nothing),
            (&drawn, "Clear.", Said::Clear),
            (&drawn, "Remove the drawings, please.", Said::Clear),
            (&drawn, "Clear the screen", Said::Clear),
        ] {
            assert_eq!(understand(text, now), said, "{text}");
        }
        // The talk key may have taken them away already, or they were never
        // there. In Control, this must not begin to clear something else.
        for now in [&guides, &drawn, &on(false)] {
            for text in [
                "Clear marks.",
                "Clear the marks.",
                "Can you clear the marks, please?",
                "Remove all marks",
                "Hide the mark.",
            ] {
                assert_eq!(understand(text, now), Said::Clear, "{text}");
            }
        }
        // At other times they are ordinary words.
        for text in ["Next.", "Done!", "Clear the drawing.", "Clear."] {
            assert!(
                matches!(
                    understand(text, &on(false)),
                    Said::Request { step: None, .. }
                ),
                "{text}"
            );
        }
        for held in [true, false] {
            for (said, action) in [
                (Said::Next, Action::Next),
                (Said::Repeat, Action::Repeat),
                (Said::Help, Action::Help),
                (Said::Clear, Action::Clear),
            ] {
                assert_eq!(decide(Situation::Working, said, held), action);
            }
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
            // These describe what to type, say where, or go on after it.
            "Type.",
            "Type my name.",
            "Type a reply to Ana.",
            "Type something nice.",
            "Type the password.",
            "Type hello in the search box.",
            "Type 5 into the first cell.",
            "Type hello and press Enter.",
            "Type hello, then send it.",
            // Something on the screen again.
            "Click OK.",
            "Click okay, please.",
            "Click so.",
            "Click the first link.",
            "Click on Save.",
            "Double-click the folder.",
            "Click twice.",
            // Nothing came before these.
            "Again.",
            "Do that again.",
            "Clear.",
            "Next.",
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
            let Said::Request { words: counted, .. } = understand(text, &on(false)) else {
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
        let said = |text: &str| understand(text, &on(false));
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
            (Paused, Said::Pause, false, Action::Pause),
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
            // The pointer is always on something, so this needs the key.
            (
                Idle,
                said("Click here"),
                false,
                Action::Ignore(Why::ClickNeedsKey),
            ),
            (Idle, said("Click here"), true, step("Click here")),
        ] {
            assert_eq!(
                decide(situation, said.clone(), held),
                action,
                "{situation:?}, {said:?}, held: {held}"
            );
        }
    }

    #[test]
    fn whoever_asks_how_is_shown_how() {
        for (text, shown) in [
            ("Show me how to add a signature.", true),
            ("Can you please show me how to print this?", true),
            ("How do I change the font?", true),
            ("how to make a table in Word", true),
            ("Teach me to use filters.", true),
            ("Explain this page.", true),
            ("What does this button do?", true),
            ("What's this?", true),
            ("What is that icon?", true),
            ("Where is the export button?", true),
            ("Where can I find the settings?", true),
            ("Where do I click to save it?", true),
            ("What is this for, please?", true),
            ("What does this error mean?", true),
            ("What are these numbers?", true),
            ("What do I do here?", true),
            ("What does it say here?", true),
            // These are to be done, or are questions about the world.
            ("What's on my calendar this week?", false),
            ("What is the weather this weekend?", false),
            ("What are my meetings this afternoon?", false),
            ("What are the opening hours of that restaurant?", false),
            ("What is the film that won the prize?", false),
            ("What are my options for a flight to Goa?", false),
            ("Where is the nearest bar?", false),
            ("What is the time here?", false),
            ("Write to Ana how to get to the station.", false),
            ("Show me the photos from Goa.", false),
            ("Open the page that explains filters.", false),
            ("Explain to Ana why I am late.", false),
            ("What is the weather in Delhi?", false),
            ("Where is the nearest bakery?", false),
            ("Scroll down.", false),
            ("", false),
        ] {
            assert_eq!(asks_to_be_shown(text), shown, "{text}");
        }
        for (chosen, used) in [
            (ModeName::Control, ModeName::Guide),
            (ModeName::Background, ModeName::Guide),
            (ModeName::Guide, ModeName::Guide),
            // Whoever wants to see a plan gets one.
            (ModeName::Preview, ModeName::Preview),
        ] {
            assert_eq!(mode_for("How do I print?", chosen), used);
        }
        assert_eq!(mode_for("Print it.", ModeName::Control), ModeName::Control);
        // "Try again" after "Do it for me" does not begin to guide again.
        for (chosen, used) in [
            (ModeName::Guide, ModeName::Control),
            (ModeName::Control, ModeName::Control),
            (ModeName::Preview, ModeName::Preview),
        ] {
            assert_eq!(mode_for("Do it for me: How do I print?", chosen), used);
        }
    }

    #[test]
    fn a_word_from_another_app_leads_to_no_look_at_it() {
        for action in [Action::Next, Action::Help] {
            assert_eq!(action.heard_elsewhere(), Action::Ignore(Why::Elsewhere));
        }
        for action in [Action::Stop, Action::Pause, Action::Repeat, Action::Clear] {
            assert_eq!(action.clone().heard_elsewhere(), action);
        }
    }

    #[test]
    fn whatever_is_said_to_a_question_is_the_answer() {
        for text in [
            "Okay.",
            "Go ahead.",
            "Continue.",
            "The resume.",
            "Next.",
            "Now.",
        ] {
            for situation in [Situation::Working, Situation::Paused] {
                let action = decide(situation, understand(text, &on(false)), true);
                let answer = Action::Tell(text.to_owned());
                assert_eq!(action.answering(text), answer, "{text}");
            }
        }
        for (text, action) in [
            ("Stop.", Action::Stop),
            ("Wait.", Action::Pause),
            ("…", Action::Ignore(Why::Nothing)),
            // Speech models write this when there was only noise.
            ("Thank you.", Action::Ignore(Why::Nothing)),
            ("Thanks for watching!", Action::Ignore(Why::Nothing)),
            ("Thanks, Ana.", Action::Tell("Thanks, Ana.".to_owned())),
        ] {
            let decided = decide(Situation::Working, understand(text, &on(false)), true);
            assert_eq!(decided.answering(text), action, "{text}");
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
