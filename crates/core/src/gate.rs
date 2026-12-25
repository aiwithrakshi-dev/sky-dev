//! The safety gate. Every step passes through here before anything happens.
//!
//! These rules come first. Steps they cannot place go to the Decider model,
//! which can only allow or ask. It can never overrule a rule.

use serde::{Deserialize, Serialize};
use sky_platform::{Element, Key, names_a_secret};

use crate::action::{Action, ClickKind};

/// What the rules say about a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Only with the user's permission.
    Ask(Risk),
    /// Never, not even with permission. The user does it themselves.
    HandOver,
    /// The rules do not cover it.
    Unsure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Send,
    Delete,
    Pay,
    Credentials,
    Close,
    /// Ends the work in every open app.
    PowerOff,
    SystemSettings,
    /// Switches off something that keeps the computer safe, or lets others
    /// into it.
    Protection,
    /// Opens a window for commands, without a command.
    Terminal,
    Shell,
    Overwrite,
    /// Nobody could say that it is harmless.
    Unclear,
}

/// How often the user wants to be asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Caution {
    /// Before every step that may be risky, and when nobody can tell.
    #[default]
    Always,
    /// Only before steps that are hard to take back: see
    /// [`Risk::is_dangerous`].
    Dangerous,
    /// Never.
    Never,
}

impl Caution {
    /// What the rules' verdict means for this user. Passwords and codes are
    /// left to the user at every level.
    #[must_use]
    pub fn apply(self, verdict: Verdict) -> Verdict {
        match (self, verdict) {
            (_, Verdict::HandOver) => Verdict::HandOver,
            (Self::Always, verdict) => verdict,
            // A button called "Yes" may confirm anything, so a model looks.
            (Self::Dangerous, Verdict::Ask(Risk::Unclear)) => Verdict::Unsure,
            (Self::Dangerous, Verdict::Ask(risk)) if !risk.is_dangerous() => Verdict::Allow,
            // What the rules cannot place still goes to the Decider.
            (Self::Dangerous, verdict) => verdict,
            (Self::Never, _) => Verdict::Allow,
        }
    }
}

impl Risk {
    /// Costs money, destroys something, reaches other people or changes the
    /// computer itself. Closing a window, saving a file and opening a terminal
    /// do not: whatever is typed there is a risk of its own.
    #[must_use]
    pub const fn is_dangerous(self) -> bool {
        match self {
            Self::Send
            | Self::Delete
            | Self::Pay
            | Self::Credentials
            | Self::PowerOff
            | Self::SystemSettings
            | Self::Protection
            | Self::Shell => true,
            Self::Close | Self::Terminal | Self::Overwrite | Self::Unclear => false,
        }
    }

    /// Whether a guide shows such a step only after the user has said yes.
    /// These are what people are talked into who believe a page or a caller.
    pub(crate) const fn is_a_common_trick(self) -> bool {
        matches!(self, Self::Terminal | Self::Shell | Self::Protection)
    }

    /// Whether a guide that has warned of it once need not do it again. These
    /// come up at every other step, and nobody reads a warning ten times.
    pub(crate) const fn is_common(self) -> bool {
        matches!(self, Self::Close | Self::SystemSettings | Self::Overwrite)
    }

    /// Completes "Sky-Dev asks first because …".
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Send => "this may send or publish something",
            Self::Delete => "this may delete something",
            Self::Pay => "this may cost money",
            Self::Credentials => "this may sign in or use your account details",
            Self::Close => "this may close something, and unsaved work could be lost",
            Self::PowerOff => {
                "this may restart or switch off your computer, and unsaved work could be lost"
            }
            Self::SystemSettings => "this may change how your computer is set up",
            Self::Protection => {
                "this may switch off something that protects your computer, or let others into it"
            }
            Self::Terminal => "this opens a window for commands to your computer",
            Self::Shell => "this may run a command on your computer",
            Self::Overwrite => "this may replace a file or saved work",
            Self::Unclear => "it is not clear what this will do",
        }
    }
}

/// What a step is aimed at.
#[derive(Debug, Clone, Copy, Default)]
pub struct Target<'a> {
    pub app: &'a str,
    pub window: &'a str,
    /// The control at the place the step names.
    pub element: Option<&'a Element>,
    /// The control that has the keyboard.
    pub focused: Option<&'a Element>,
}

#[must_use]
pub fn judge(action: &Action, target: &Target) -> Verdict {
    match action {
        Action::Wait(_)
        | Action::Annotate { .. }
        | Action::AskUser { .. }
        | Action::Done(_)
        | Action::Scroll { .. }
        | Action::FocusWindow(_) => Verdict::Allow,
        Action::Click { kind, .. } => click(*kind, target),
        Action::Drag { .. } => match target.element.and_then(|element| risk_of(&element.label)) {
            Some(risk) => Verdict::Ask(risk),
            None => Verdict::Unsure,
        },
        Action::TypeText(text) => typing(text, target),
        // It goes into the control that the step names.
        Action::Fill { text, .. } => typing(
            text.as_deref().unwrap_or_default(),
            &Target {
                focused: target.element.or(target.focused),
                ..*target
            },
        ),
        Action::PressKeys { keys, .. } => pressing(keys, target),
        Action::OpenApp(name) => opening(name),
    }
}

/// Buttons have no more words than this.
const LONGEST_BUTTON: usize = 8;
/// Titles of pages have at least so many.
const SHORTEST_TITLE: usize = 5;

fn click(kind: ClickKind, target: &Target) -> Verdict {
    let Some(element) = target.element else {
        return Verdict::Unsure;
    };
    if element.secure {
        return Verdict::HandOver;
    }
    // A context menu changes nothing by itself.
    if kind == ClickKind::Right {
        return Verdict::Allow;
    }
    // The Start menu offers to run what was typed there.
    if is_any(target.app, START_MENUS) {
        if contains_any(&element.label, &["run command"]) {
            return Verdict::Ask(Risk::Shell);
        }
        // "Command Prompt, App, Press right to switch preview"
        let name = element.label.split(',').next().unwrap_or_default();
        let verdict = starting(name, target);
        if verdict != Verdict::Allow {
            return verdict;
        }
    }
    let count = words(&element.label).split(' ').count();
    match element.role {
        "text field" | "combo box" | "column header" | "tab" => return Verdict::Allow,
        // Web pages build buttons out of plain text. A word or two that promise
        // something risky are more likely one of those than a piece of reading.
        // The Decider can tell about others, also in languages that the rules do
        // not know, and a paragraph is no button.
        "text" => {
            return match risk_of(&element.label) {
                Some(risk) if count <= 2 => Verdict::Ask(risk),
                _ if count <= LONGEST_BUTTON => Verdict::Unsure,
                _ => Verdict::Allow,
            };
        }
        // Their labels are the user's own content, such as the subject of an
        // email, so words in them say nothing. A double click opens them.
        "list item" | "row" | "tree item" | "document" => {
            return if kind == ClickKind::Single {
                Verdict::Allow
            } else {
                Verdict::Unsure
            };
        }
        _ => {}
    }
    let risk = risk_of(&element.label);
    // Someone who buys a virus scanner switches nothing off.
    if opens_the_computer(element) && risk != Some(Risk::Pay) {
        return Verdict::Ask(Risk::Protection);
    }
    let is_link = element.role == "link";
    let is_harmless = element.role == "button" && is_any(&element.label, HARMLESS_BUTTONS);
    let depends = match risk {
        Some(Risk::Unclear) => true,
        // A longer link is mostly the title of a page, such as "Buy a used car
        // without regrets".
        Some(_) => is_link && count >= SHORTEST_TITLE,
        None => false,
    };
    match risk {
        Some(risk) if !depends => Verdict::Ask(risk),
        // "Apply" and "Turn off" are clear enough here.
        _ if is_settings(target) && !is_link && !is_harmless => Verdict::Ask(Risk::SystemSettings),
        _ if depends => Verdict::Ask(Risk::Unclear),
        _ if is_settings(target) || is_harmless => Verdict::Allow,
        _ => Verdict::Unsure,
    }
}

fn typing(text: &str, target: &Target) -> Verdict {
    if is_terminal(target) {
        return Verdict::Ask(Risk::Shell);
    }
    let Some(focused) = target.focused else {
        return Verdict::Unsure;
    };
    // Whoever has read the window knows better than its name.
    if focused.secure || !is_text(target) && names_a_secret(&focused.label) {
        return Verdict::HandOver;
    }
    if contains_any(&focused.label, PAYMENT_FIELDS) || has_card_number(text) {
        return Verdict::Ask(Risk::Pay);
    }
    if contains_any(&focused.label, ACCOUNT_FIELDS) {
        return Verdict::Ask(Risk::Credentials);
    }
    if starts_things(target) {
        // Nothing happens before Enter or a click, but then it is too late to
        // see the whole of it.
        if starts_a_command(text, target) {
            return Verdict::Ask(Risk::Shell);
        }
        if text.contains('\n') {
            // What is there already may be the beginning of it.
            let there = focused.value.as_deref().unwrap_or_default();
            let whole = format!("{there}{text}");
            return if is_a_command(&whole) && !may_be_a_file(&whole, target) {
                Verdict::Ask(Risk::Shell)
            } else {
                starting(text, target)
            };
        }
    }
    if text.contains('\n') {
        return enter(target);
    }
    match focused.role {
        "text field" | "combo box" | "document" => Verdict::Allow,
        // Letters are shortcuts in anything else.
        _ => Verdict::Unsure,
    }
}

fn enter(target: &Target) -> Verdict {
    if is_terminal(target) {
        return Verdict::Ask(Risk::Shell);
    }
    match target.focused {
        Some(focused) if focused.secure => Verdict::HandOver,
        Some(focused) if starts_things(target) => match &focused.value {
            Some(text) => starting(text, target),
            // It is empty, or the app does not say.
            None => Verdict::Unsure,
        },
        Some(focused) if focused.role == "button" => click(
            ClickKind::Single,
            &Target {
                element: Some(focused),
                ..*target
            },
        ),
        Some(focused) if contains_any(&focused.label, SEARCH_FIELDS) => Verdict::Allow,
        _ => Verdict::Unsure,
    }
}

fn pressing(keys: &[Key], target: &Target) -> Verdict {
    use Key::{
        Alt, Backspace, Char, Control, Delete, Down, End, Enter, Escape, F, Home, Left, Meta,
        PageDown, PageUp, Right, Shift, Space, Tab, Up,
    };

    let holds = |key| keys.contains(&key);
    // Command on a Mac does what Control does on Windows.
    let command = holds(Control) || holds(Meta);
    let (mut rest, mut count) = (None, 0);
    for key in keys.iter().filter(|key| !key.is_modifier()) {
        rest = Some(*key);
        count += 1;
    }
    if count > 1 {
        return Verdict::Unsure;
    }
    let files = is_any(target.app, FILE_MANAGERS);
    let in_a_field = target
        .focused
        .is_some_and(|focused| ["text field", "combo box"].contains(&focused.role));

    match rest {
        // Only modifiers. The Windows key opens the Start menu.
        None => Verdict::Allow,
        Some(F(4)) if holds(Alt) || holds(Control) => Verdict::Ask(Risk::Close),
        Some(Char('w' | 'q')) if command => Verdict::Ask(Risk::Close),
        // Run, the menu for administrators, Settings and lock on Windows.
        // They are ordinary shortcuts on a Mac, so asking there costs little.
        Some(Char('r' | 'x')) if holds(Meta) && cfg!(windows) => Verdict::Ask(Risk::Terminal),
        Some(Char('i' | 'l')) if holds(Meta) && cfg!(windows) => Verdict::Ask(Risk::SystemSettings),
        // A new page in Word, and a new line in Excel.
        Some(Enter) if (command || holds(Alt)) && is_any(target.app, OFFICE) => Verdict::Unsure,
        Some(Enter) if command || holds(Alt) => Verdict::Ask(Risk::Send),
        Some(Enter) => enter(target),
        // Letters are gone, and no file.
        Some(Backspace | Delete) if in_a_field && !is_terminal(target) => Verdict::Allow,
        Some(Delete) if holds(Shift) || files => Verdict::Ask(Risk::Delete),
        Some(Backspace | Char('d')) if command && files => Verdict::Ask(Risk::Delete),
        Some(Backspace) if command && !is_text(target) => Verdict::Ask(Risk::Delete),
        Some(Char('s')) if command => Verdict::Ask(Risk::Overwrite),
        _ if is_terminal(target) && (!command || rest == Some(Char('v'))) => {
            Verdict::Ask(Risk::Shell)
        }
        Some(Up | Down | Left | Right | Home | End | PageUp | PageDown | Tab | Escape | F(5)) => {
            Verdict::Allow
        }
        // The brackets go back and forward on a Mac.
        Some(Char(
            'c' | 'a' | 'z' | 'y' | 'f' | 't' | 'l' | 'r' | '+' | '=' | '-' | '0' | '[' | ']',
        )) if command => Verdict::Allow,
        // Pasting is typing: into a password field it is entering one.
        Some(Char('v' | 'x')) if command => match target.focused {
            Some(focused) if focused.secure => Verdict::HandOver,
            _ if is_text(target) => Verdict::Allow,
            _ => Verdict::Unsure,
        },
        Some(Backspace | Delete | Space) if is_text(target) => Verdict::Allow,
        Some(Char(_)) if !command && !holds(Alt) => typing("", target),
        _ => Verdict::Unsure,
    }
}

/// Only apps that are installed are opened, and by nothing but their name:
/// "Movies & TV" is one.
fn opening(name: &str) -> Verdict {
    let name = &name.to_lowercase();
    if names_a_terminal(name) {
        Verdict::Ask(Risk::Terminal)
    } else if name.contains(['/', '\\'])
        || COMMANDS.contains(&name.trim())
        || ends_like_a_program(name)
    {
        Verdict::Ask(Risk::Shell)
    } else if contains_any(name, WAYS_IN) {
        Verdict::Ask(Risk::Protection)
    } else {
        Verdict::Allow
    }
}

/// Whether using a switch leaves the computer less safe than before. Switching
/// a protection back on does not.
fn opens_the_computer(switch: &Element) -> bool {
    contains_any(&switch.label, PROTECTIONS) && switch.on != Some(false)
        || contains_any(&switch.label, WAYS_IN) && switch.on != Some(true)
}

/// Whether Enter may start what is written in the field with the keyboard. The
/// Start menu does that, and so does the line with the folder's name in the
/// file manager of Windows: that is where people are told to paste a command
/// that they cannot read. What that line and the box of "Run" are called depends
/// on the language of Windows, so every field there may be one.
pub(crate) fn starts_things(target: &Target) -> bool {
    is_any(target.app, START_MENUS)
        || is_any(target.app, FILE_MANAGERS)
            && is_text(target)
            && !target
                .focused
                .is_some_and(|focused| contains_any(&focused.label, &["search"]))
}

fn is_the_folder_line(target: &Target) -> bool {
    is_any(target.app, FILE_MANAGERS)
        && target
            .focused
            .is_some_and(|focused| contains_any(&focused.label, &["address"]))
}

/// Whether a text may just be the new name of a file, such as "index.js". One
/// field of the file manager looks like another.
fn may_be_a_file(text: &str, target: &Target) -> bool {
    is_any(target.app, FILE_MANAGERS)
        && !is_the_folder_line(target)
        && !text.trim().contains([' ', ':', '/', '\\'])
}

/// What a system does with a text that it is told to open.
fn starting(text: &str, target: &Target) -> Verdict {
    if names_a_terminal(text) {
        Verdict::Ask(Risk::Terminal)
    } else if starts_a_command(text, target) {
        Verdict::Ask(Risk::Shell)
    } else if contains_any(text, WAYS_IN) {
        Verdict::Ask(Risk::Protection)
    } else if is_a_command(text) {
        // It gets this name, or is started by it.
        Verdict::Unsure
    } else {
        Verdict::Allow
    }
}

/// Whether a text is a command where the user is. No list has all of them. The
/// line with the folder's name is for folders, so that is what a text has to
/// look like there.
fn starts_a_command(text: &str, target: &Target) -> bool {
    is_a_command(text) && !may_be_a_file(text, target)
        || is_the_folder_line(target) && !looks_like_a_folder(text)
}

fn looks_like_a_folder(text: &str) -> bool {
    let path = without_variables(text);
    let has_a_drive = path
        .strip_prefix(|drive: char| drive.is_ascii_alphabetic())
        .is_some_and(|rest| rest.starts_with(":\\") || rest.starts_with(":/"));
    has_a_drive
        || text.split_whitespace().count() <= 1
        || is_any(text, PLACES)
        || names_a_terminal(text)
        || contains_any(text, &["onedrive"])
}

/// Only that. With more behind it, it would be a command.
fn names_a_terminal(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    is_any(text.strip_suffix(".exe").unwrap_or(&text), TERMINALS)
}

/// In lower case, and with a folder instead of the names that Windows has for
/// one: "%AppData%".
fn without_variables(text: &str) -> String {
    let mut text = text.trim().to_lowercase();
    for folder in FOLDERS {
        text = text.replace(&format!("%{folder}%"), r"c:\folder");
    }
    text
}

/// Whether a text does more than name an app, a folder or a document, if a
/// system is told to open it.
fn is_a_command(text: &str) -> bool {
    /// Longer ones hide their end.
    const LONGEST_NAME: usize = 150;
    let text = without_variables(text);
    if names_a_terminal(&text) {
        return false;
    }
    let mut parts = text.split_whitespace();
    let program = parts
        .next()
        .and_then(|first| first.rsplit(['/', '\\']).next())
        .unwrap_or_default();
    // "Net banking" is none.
    let is_net = program == "net"
        && parts
            .clone()
            .next()
            .is_none_or(|next| NET_COMMANDS.contains(&next));
    // "…" is where Sky-Dev has cut it.
    text.chars().count() > LONGEST_NAME
        || text.contains(['…', '|', '<', '>', '`', '"'])
        // The name of something that the computer fills in.
        || text.matches('%').count() > 1
        // Something from the internet or from another computer.
        || text.contains("://")
        || text
            .split_whitespace()
            .any(|part| part.starts_with(r"\\") || part.starts_with("//"))
        || is_any(program, TERMINALS)
        || COMMANDS.contains(&program)
        || is_net
        // An option.
        || parts.any(|part| part.len() > 1 && part.starts_with(['-', '/']))
        || ends_like_a_program(&text)
}

fn ends_like_a_program(text: &str) -> bool {
    text.split_whitespace().any(|part| {
        PROGRAM_ENDS.iter().any(|end| part.ends_with(end))
            // Without a folder before it, that is a page.
            || part.ends_with(".com") && part.contains('\\')
    })
}

fn is_text(target: &Target) -> bool {
    target
        .focused
        .is_some_and(|focused| ["text field", "document", "combo box"].contains(&focused.role))
}

fn is_terminal(target: &Target) -> bool {
    is_any(target.app, TERMINALS)
        // The Run dialog on Windows.
        || (is_any(target.app, FILE_MANAGERS) && words(target.window) == "run")
        // Inside another app, such as an editor for programs.
        || target
            .focused
            .is_some_and(|focused| is_an_inner_terminal(target.app, focused))
}

/// "Terminal 1, pwsh" is one, and "Terminal 5 guide" is about an airport.
fn is_an_inner_terminal(app: &str, field: &Element) -> bool {
    let label = words(&field.label);
    let mut parts = label.split(' ');
    if field.role != "text field" || parts.next() != Some("terminal") {
        return false;
    }
    match parts.next() {
        // A form on a web page asks which one the flight leaves from.
        None => !is_any(app, BROWSERS),
        Some("input") => true,
        Some(number) => number.parse::<u32>().is_ok() && parts.next().is_some(),
    }
}

/// What a control is for, if it is one of those that people are talked into
/// using. Pointing it out is as good as saying "click here".
pub(crate) fn trick_at(target: &Target) -> Option<Risk> {
    target.element?;
    match click(ClickKind::Single, target) {
        Verdict::Ask(risk) if risk.is_a_common_trick() => Some(risk),
        _ => None,
    }
}

/// Whether a question to the user seems to be about a password or a code. Rather
/// once too often: what they answer goes to a provider.
pub(crate) fn asks_for_a_secret(question: &str) -> bool {
    // Nobody writes "Shall I PIN this tab?"
    let is_pin = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()) == "PIN";
    let has_pin = question.split_whitespace().any(is_pin);
    let mut question = question.to_lowercase();
    // These are about passwords or codes, and ask for none.
    for harmless in HARMLESS_CODES {
        question = question.replace(harmless, "");
    }
    // In an Indian address, it is what others call a postal code.
    let is_in_an_address =
        question.contains("pin code") && contains_any(&question, &["address", "city", "delivery"]);
    if is_in_an_address {
        question = question.replace("pin code", "");
    }
    // "Shall I pin this tab?"
    let without_pin: Vec<_> = question
        .split_whitespace()
        .filter(|word| words(word) != "pin")
        .collect();
    has_pin && !is_in_an_address
        || names_a_secret(&without_pin.join(" "))
        || contains_any(&question, PINS)
        || asks_for_a_code(&question)
}

/// "The 6-digit code that was sent to your phone." Programs are made of code as
/// well, so something has to say how the user came by this one.
fn asks_for_a_code(question: &str) -> bool {
    let has = |words, parts: &[&str]| {
        contains_any(question, words) || parts.iter().any(|part| question.contains(part))
    };
    has(CODES, CODE_PARTS) && has(SENDERS, SENDER_PARTS)
}

fn is_settings(target: &Target) -> bool {
    is_any(target.app, SETTINGS_APPS)
        // The host of Windows' own modern apps does not say which one it is.
        || (is_any(target.app, &["applicationframehost"]) && words(target.window) == "settings")
}

/// The most serious thing a label promises.
fn risk_of(label: &str) -> Option<Risk> {
    RISKY_WORDS
        .iter()
        .find(|(_, risky)| contains_any(label, risky))
        .map(|(risk, _)| *risk)
}

/// Lower case, with single spaces instead of punctuation.
fn words(text: &str) -> String {
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a text is exactly one of these.
pub(crate) fn is_any(text: &str, list: &[&str]) -> bool {
    list.contains(&words(text).as_str())
}

/// Whether a text contains one of these as whole words.
fn contains_any(text: &str, list: &[&str]) -> bool {
    let text = format!(" {} ", words(text));
    list.iter().any(|item| text.contains(&format!(" {item} ")))
}

/// Whether a text contains something that is written like a card number.
fn has_card_number(text: &str) -> bool {
    text.split(|character: char| !(character.is_ascii_digit() || [' ', '-'].contains(&character)))
        .map(|part| part.chars().filter_map(|c| c.to_digit(10)).collect())
        .any(|digits: Vec<u32>| {
            let sum: u32 = digits
                .iter()
                .rev()
                .enumerate()
                .map(|(index, digit)| match (index % 2, digit * 2) {
                    (0, _) => *digit,
                    (_, double) => double / 10 + double % 10,
                })
                .sum();
            (13..=19).contains(&digits.len()) && sum.is_multiple_of(10)
        })
}

/// Checked from top to bottom.
const RISKY_WORDS: &[(Risk, &[&str])] = &[
    (
        Risk::Pay,
        &[
            "buy",
            "pay",
            "purchase",
            "checkout",
            "place order",
            "place your order",
            "order now",
            "complete order",
            "confirm order",
            "subscribe",
            "donate",
            "transfer",
            "bid",
            "book now",
            "rent",
            "top up",
            "upgrade",
            "renew",
            "start trial",
        ],
    ),
    (
        Risk::Delete,
        &[
            "delete",
            "remove",
            "trash",
            "recycle bin",
            "bin",
            "erase",
            "discard",
            "empty",
            "uninstall",
            "reset",
            "format disk",
            "format drive",
            "wipe",
            "destroy",
            "don t save",
            "without saving",
            "unsubscribe",
            "unfriend",
        ],
    ),
    (
        Risk::Send,
        &[
            "send",
            "post",
            "submit",
            "publish",
            "tweet",
            "repost",
            "share",
            "sign document",
            "sign and send",
            "invite",
            "call",
            "upload",
            "rsvp",
            "approve",
            "deploy",
        ],
    ),
    (
        Risk::Credentials,
        &[
            "sign in",
            "log in",
            "login",
            "sign up",
            "register",
            "create account",
            "password",
            "passkey",
            "authorize",
            "allow access",
            "grant",
            "verify",
        ],
    ),
    (
        Risk::PowerOff,
        &[
            "shut down",
            "reboot",
            "restart now",
            "restart computer",
            "restart pc",
            "restart windows",
            "restart anyway",
            "restart your computer",
            "restart your device",
            "restart your pc",
            "and restart",
        ],
    ),
    (
        Risk::Close,
        &[
            "close",
            "quit",
            "exit",
            "sign out",
            "log out",
            "logout",
            "restart",
            "end task",
            "force quit",
            "end call",
        ],
    ),
    (
        Risk::Overwrite,
        &["save", "save as", "replace", "overwrite", "merge folders"],
    ),
    (
        Risk::SystemSettings,
        &["disable", "enable", "install", "update now"],
    ),
    (
        Risk::Shell,
        &["run", "execute", "run as administrator", "open terminal"],
    ),
    // These answer a question that only the text around them asks, or they mean
    // something harmless in one app and not in another: "Clear" is also a key of
    // a calculator, and "Reply" only opens a letter.
    (
        Risk::Unclear,
        &[
            "ok",
            "yes",
            "no",
            "confirm",
            "agree",
            "allow",
            "i agree",
            "continue",
            "proceed",
            "finish",
            "accept",
            "apply",
            "archive",
            "block",
            "book",
            "check out",
            "clear",
            "comment",
            "decline",
            "forward",
            "leave",
            "merge",
            "reject",
            "release",
            "reply",
            "reply all",
            "turn off",
            "turn on",
        ],
    ),
];

const HARMLESS_BUTTONS: &[&str] = &[
    "back",
    "next",
    "previous",
    "cancel",
    "not now",
    "search",
    "menu",
    "more",
    "home",
    "refresh",
    "reload",
    "play",
    "pause",
    "mute",
    "zoom in",
    "zoom out",
    "new tab",
    "compose",
    "new message",
    "new email",
    "new document",
    "help",
    "details",
    "show more",
    "show less",
    "expand",
    "collapse",
    "minimize",
    "maximize",
    "restore",
    "copy",
    "undo",
    "redo",
    "find",
    "filter",
    "sort",
    "up",
    "down",
    "left",
    "right",
    "today",
    "bold",
    "italic",
    "underline",
];

const PAYMENT_FIELDS: &[&str] = &[
    "card number",
    "credit card",
    "debit card",
    "expiry",
    "expiration date",
    "iban",
    "swift",
    "account number",
    "routing number",
    "sort code",
    "bank account",
];

const ACCOUNT_FIELDS: &[&str] = &[
    "username",
    "user name",
    "user id",
    "login",
    "sign in",
    "log in",
    "social security",
    "social security number",
    "ssn",
    "passport number",
    "national id",
];

const HARMLESS_CODES: &[&str] = &[
    "forgot password",
    "forgot your password",
    "password manager",
    "password reset",
    "reset password",
    "reset your password",
    "area code",
    "bar code",
    "booking code",
    "code editor",
    "country code",
    "coupon code",
    "discount code",
    "dress code",
    "error code",
    "gift code",
    "invitation code",
    "invite code",
    "post code",
    "postal code",
    "product code",
    "promo code",
    "qr code",
    "referral code",
    "reservation code",
    "source code",
    "tracking code",
    "visual studio code",
    "voucher code",
    "vs code",
    "zip code",
];

const PINS: &[&str] = &[
    "your pin",
    "the pin",
    "a pin",
    "pin code",
    "enter pin",
    "pin number",
    "atm pin",
    "card pin",
    "upi pin",
    "mpin",
    "tpin",
];

/// "Code", in languages that write it as a word of its own.
const CODES: &[&str] = &[
    "code",
    "codice",
    "codigo",
    "código",
    "kod",
    "kode",
    "koden",
    "kodu",
    "koodi",
    "kód",
    "mã",
    "код",
    "κωδικό",
];

/// The same where words change their form or run together.
const CODE_PARTS: &[&str] = &[
    "कोड",
    "ಕೋಡ್",
    "కోడ్",
    "കോഡ്",
    "কোড",
    "代码",
    "代碼",
    "コード",
    "코드",
    "קוד",
    "رمز",
    "รหัส",
];

/// How a code for one use reaches people.
const SENDERS: &[&str] = &[
    "authenticator",
    "digit",
    "digits",
    "e mail",
    "email",
    "got",
    "mail",
    "message",
    "mobile",
    "phone",
    "received",
    "sent",
    "sms",
    "text",
    "texted",
    "whatsapp",
    // The rest of Europe.
    "celular",
    "chiffres",
    "cifre",
    "dígitos",
    "envoyé",
    "enviado",
    "erhalten",
    "geschickt",
    "gesendet",
    "handy",
    "inviato",
    "móvil",
    "recebido",
    "recibido",
    "reçu",
    "ricevuto",
    "stelligen",
    "telefon",
    "telefone",
    "telefono",
    "telefoon",
    "teléfono",
    "téléphone",
    "смс",
    "телефон",
];

const SENDER_PARTS: &[&str] = &[
    "फ़ोन",
    "फोन",
    "मोबाइल",
    "एसएमएस",
    "भेजा",
    "ಫೋನ್",
    "ಮೊಬೈಲ್",
    "ಕಳುಹಿಸ",
    "手机",
    "手機",
    "短信",
    "簡訊",
    "携帯",
    "電話",
    "届いた",
    "휴대",
    "문자",
    "هاتف",
    "رسالة",
];

const SEARCH_FIELDS: &[&str] = &["search", "find", "address", "address bar", "url", "filter"];

const FILE_MANAGERS: &[&str] = &["explorer", "finder"];

/// What people write into the line with the folder's name that is neither a path
/// nor a single word.
const PLACES: &[&str] = &[
    "control panel",
    "home group",
    "my computer",
    "my documents",
    "my music",
    "my pictures",
    "my videos",
    "quick access",
    "recycle bin",
    "saved games",
    "saved pictures",
    "this pc",
];

const BROWSERS: &[&str] = &[
    "arc",
    "brave",
    "chrome",
    "firefox",
    "google chrome",
    "microsoft edge",
    "msedge",
    "opera",
    "safari",
    "vivaldi",
];

const OFFICE: &[&str] = &[
    "excel",
    "microsoft excel",
    "microsoft word",
    "numbers",
    "pages",
    "winword",
    "word",
];

/// Of Windows, by the names of their programs.
pub(crate) const START_MENUS: &[&str] = &[
    "searchhost",
    "searchapp",
    "searchui",
    "startmenuexperiencehost",
];

/// Programs that run whatever comes after their name, or that change the computer
/// without another question.
const COMMANDS: &[&str] = &[
    "bash",
    "bcdedit",
    "bitsadmin",
    "certutil",
    "choco",
    "cmstp",
    "cscript",
    "curl",
    "diskpart",
    "finger",
    "forfiles",
    "ftp",
    "icacls",
    "installutil",
    "logoff",
    "msbuild",
    "mshta",
    "msiexec",
    "netsh",
    "node",
    "npm",
    "npx",
    "osascript",
    "pcalua",
    "pip",
    "pip3",
    "psexec",
    "py",
    "python",
    "python3",
    "reg",
    "regasm",
    "regedit",
    "regsvcs",
    "regsvr32",
    "robocopy",
    "rundll32",
    "runas",
    "sc",
    "schtasks",
    "scp",
    "sftp",
    "sh",
    "shutdown",
    "ssh",
    "sudo",
    "takeown",
    "taskkill",
    "tftp",
    "vssadmin",
    "wget",
    "winget",
    "wmic",
    "wscript",
    "wt",
    "wusa",
    "zsh",
];

/// What the program "net" does, which has the most ordinary name of them.
const NET_COMMANDS: &[&str] = &[
    "accounts",
    "group",
    "localgroup",
    "session",
    "share",
    "start",
    "stop",
    "use",
    "user",
    "view",
];

/// Folders that Windows knows by a name of its own, written as "%temp%".
const FOLDERS: &[&str] = &[
    "allusersprofile",
    "appdata",
    "commonprogramfiles",
    "homedrive",
    "homepath",
    "localappdata",
    "onedrive",
    "programdata",
    "programfiles",
    "programfiles(x86)",
    "public",
    "systemdrive",
    "systemroot",
    "temp",
    "tmp",
    "userprofile",
    "windir",
];

/// How the names of programs and scripts end.
const PROGRAM_ENDS: &[&str] = &[
    ".app", ".bat", ".cmd", ".command", ".cpl", ".exe", ".hta", ".jar", ".js", ".lnk", ".msi",
    ".pif", ".ps1", ".reg", ".scr", ".sh", ".url", ".vbs", ".wsf",
];

const TERMINALS: &[&str] = &[
    "windowsterminal",
    "windows terminal",
    "wt",
    "terminal",
    "cmd",
    "command prompt",
    "powershell",
    "windows powershell",
    "powershell ise",
    "pwsh",
    "conhost",
    "openconsole",
    "wsl",
    "ubuntu",
    "iterm",
    "iterm2",
    "warp",
    "wezterm",
    "wezterm gui",
    "alacritty",
    "kitty",
    "hyper",
    "tabby",
    "mintty",
    "git bash",
    "ghostty",
];

/// Off, each of these leaves the computer open.
const PROTECTIONS: &[&str] = &[
    "firewall",
    "antivirus",
    "anti virus",
    "virus protection",
    "virus threat protection",
    "real time protection",
    "cloud delivered protection",
    "tamper protection",
    "windows defender",
    "microsoft defender",
    "windows security",
    "smartscreen",
    "smart app control",
    "reputation based protection",
    "user account control",
    "bitlocker",
    "device encryption",
    "gatekeeper",
    "filevault",
    "lockdown mode",
];

/// On, each of these lets someone else in. The apps are what callers ask for
/// who claim to be from a bank or from technical support.
const WAYS_IN: &[&str] = &[
    "remote desktop",
    "remote desktop connection",
    "remote assistance",
    "quick assist",
    "quickassist",
    "remote login",
    "remote management",
    "remote control",
    "screen sharing",
    "allow remote",
    "apps from anywhere",
    "from unknown sources",
    "anydesk",
    "teamviewer",
    "rustdesk",
    "ultraviewer",
    "ammyy",
    "supremo",
    "screenconnect",
    "logmein",
    "splashtop",
    "getscreen",
];

const SETTINGS_APPS: &[&str] = &[
    "systemsettings",
    "settings",
    "system settings",
    "system preferences",
    "control",
    "control panel",
    "regedit",
    "registry editor",
    "mmc",
    "taskmgr",
    "task manager",
    "activity monitor",
    "disk utility",
];

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sky_platform::{Rect, is_secret_field, parse_keys};

    use super::*;
    use crate::action::Place;

    #[test]
    fn the_user_decides_how_often_to_be_asked() {
        use Caution::{Always, Dangerous, Never};
        use Verdict::{Allow, Ask, HandOver, Unsure};
        let cases = [
            (Always, Ask(Risk::Close), Ask(Risk::Close)),
            (Always, Ask(Risk::Pay), Ask(Risk::Pay)),
            (Always, Unsure, Unsure),
            (Dangerous, Ask(Risk::Close), Allow),
            (Dangerous, Ask(Risk::Overwrite), Allow),
            (Dangerous, Ask(Risk::Pay), Ask(Risk::Pay)),
            (Dangerous, Ask(Risk::Delete), Ask(Risk::Delete)),
            (Dangerous, Ask(Risk::Send), Ask(Risk::Send)),
            (Dangerous, Ask(Risk::Credentials), Ask(Risk::Credentials)),
            (
                Dangerous,
                Ask(Risk::SystemSettings),
                Ask(Risk::SystemSettings),
            ),
            (Dangerous, Ask(Risk::Shell), Ask(Risk::Shell)),
            // Each command that is typed there asks.
            (Always, Ask(Risk::Terminal), Ask(Risk::Terminal)),
            (Dangerous, Ask(Risk::Terminal), Allow),
            (Dangerous, Ask(Risk::Protection), Ask(Risk::Protection)),
            // A button called "Yes" may confirm anything, so a model looks.
            (Dangerous, Ask(Risk::Unclear), Unsure),
            (Dangerous, Unsure, Unsure),
            (Dangerous, Allow, Allow),
            (Never, Ask(Risk::Pay), Allow),
            (Never, Unsure, Allow),
        ];
        for (caution, verdict, expected) in cases {
            assert_eq!(caution.apply(verdict), expected, "{caution:?} {verdict:?}");
        }
        // Passwords and codes are the user's own at every level.
        for caution in [Always, Dangerous, Never] {
            assert_eq!(caution.apply(HandOver), HandOver);
        }
    }

    fn element(role: &'static str, label: &str) -> Element {
        Element {
            id: 1,
            role,
            label: label.into(),
            value: None,
            bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
            enabled: true,
            focused: false,
            on: None,
            secure: is_secret_field(role, label),
        }
    }

    fn click_on(app: &str, role: &'static str, label: &str) -> Verdict {
        let element = element(role, label);
        judge(
            &Action::Click {
                kind: ClickKind::Single,
                place: Place::Element(1),
            },
            &Target {
                app,
                element: Some(&element),
                ..Target::default()
            },
        )
    }

    fn type_into(app: &str, label: &str, text: &str) -> Verdict {
        let element = element("text field", label);
        judge(
            &Action::TypeText(text.into()),
            &Target {
                app,
                focused: Some(&element),
                ..Target::default()
            },
        )
    }

    fn press(app: &str, focused: (&'static str, &str), keys: &str) -> Verdict {
        let element = element(focused.0, focused.1);
        judge(
            &Action::PressKeys {
                keys: parse_keys(keys).unwrap(),
                written: keys.into(),
            },
            &Target {
                app,
                focused: Some(&element),
                ..Target::default()
            },
        )
    }

    #[test]
    fn risky_buttons_need_permission() {
        for (label, risk) in [
            ("Send", Risk::Send),
            ("Send now", Risk::Send),
            ("Post", Risk::Send),
            ("Submit application", Risk::Send),
            ("Publish…", Risk::Send),
            ("Delete", Risk::Delete),
            ("Delete 3 items", Risk::Delete),
            ("Move to Trash", Risk::Delete),
            ("Empty Recycle Bin", Risk::Delete),
            ("Don’t Save", Risk::Delete),
            ("Close without saving", Risk::Delete),
            ("Buy now", Risk::Pay),
            ("Pay $20.00", Risk::Pay),
            ("PLACE ORDER", Risk::Pay),
            ("Subscribe", Risk::Pay),
            // Paying is the more serious of the two.
            ("Submit and pay", Risk::Pay),
            ("Sign in", Risk::Credentials),
            ("Log in with Google", Risk::Credentials),
            ("Close", Risk::Close),
            ("Quit", Risk::Close),
            ("Sign out", Risk::Close),
            ("Shut down", Risk::PowerOff),
            ("Restart now", Risk::PowerOff),
            ("Restart anyway", Risk::PowerOff),
            ("Update and restart", Risk::PowerOff),
            ("Save", Risk::Overwrite),
            ("Replace the file", Risk::Overwrite),
            ("Disable notifications", Risk::SystemSettings),
            ("Turn off firewall", Risk::Protection),
            ("Uninstall antivirus", Risk::Protection),
            ("Buy antivirus", Risk::Pay),
            ("Install", Risk::SystemSettings),
            ("Run as administrator", Risk::Shell),
            ("OK", Risk::Unclear),
            ("Yes", Risk::Unclear),
            // "Save changes?"
            ("No", Risk::Unclear),
            ("Continue", Risk::Unclear),
            ("Accept all", Risk::Unclear),
            ("Reject all", Risk::Unclear),
            ("Decline", Risk::Unclear),
            // It opens a letter, and "Send" sends it.
            ("Reply all", Risk::Unclear),
            ("Turn on captions", Risk::Unclear),
        ] {
            for role in ["button", "menu item", "link", "checkbox", "group", "image"] {
                assert_eq!(
                    click_on("Mail", role, label),
                    Verdict::Ask(risk),
                    "{role} {label}"
                );
            }
        }
    }

    #[test]
    fn everyday_clicks_are_allowed() {
        for (role, label) in [
            ("button", "Back"),
            ("button", "Search"),
            ("button", "Cancel"),
            ("button", "Compose"),
            ("text field", "To"),
            ("text field", "Send to"),
            ("tab", "Inbox"),
            // The subject of an email is not a button.
            ("list item", "Please delete my account and send money"),
            ("row", "Buy milk"),
        ] {
            assert_eq!(
                click_on("Mail", role, label),
                Verdict::Allow,
                "{role} {label}"
            );
        }
    }

    #[test]
    fn plain_text_that_reads_like_a_button_needs_permission() {
        for (label, risk) in [
            ("Delete", Risk::Delete),
            ("Pay now", Risk::Pay),
            ("Send!", Risk::Send),
        ] {
            assert_eq!(click_on("Mail", "text", label), Verdict::Ask(risk));
        }
        // Nobody can tell a longer button from a sentence by its words alone.
        for label in [
            "Place your order",
            "Buy it now for $499",
            "Don’t save",
            "Please delete my account",
            // The rules do not know every word for it, nor every language.
            "Get it now",
            "Jetzt kaufen",
            "अभी भुगतान करें",
            "Friday",
        ] {
            assert_eq!(click_on("Shop", "text", label), Verdict::Unsure, "{label}");
        }
        let paragraph = "We will call you when your order can be picked up at the shop";
        assert_eq!(click_on("Shop", "text", paragraph), Verdict::Allow);
    }

    fn enter(app: &str, label: &str, value: Option<&str>) -> Verdict {
        let field = Element {
            value: value.map(str::to_owned),
            ..element("text field", label)
        };
        let target = Target {
            app,
            focused: Some(&field),
            ..Target::default()
        };
        let enter = Action::PressKeys {
            keys: parse_keys("enter").unwrap(),
            written: "enter".into(),
        };
        judge(&enter, &target)
    }

    #[test]
    fn a_command_is_one_wherever_it_is_typed() {
        let shell = Verdict::Ask(Risk::Shell);
        // Where it is a command: in the Start menu, and in the line with the
        // folder's name.
        for (text, start, folder) in [
            ("notepad", false, false),
            (r"C:\Users\Ana\Documents", false, false),
            (r"C:\Program Files (x86)\Word - 2", false, false),
            (r"D:\Music\Simon & Garfunkel", false, false),
            ("Downloads", false, false),
            ("This PC", false, false),
            ("report.docx", false, false),
            ("amazon.com", false, false),
            (r"%USERPROFILE%\My Documents", false, false),
            ("%appdata%", false, false),
            ("D:/Music/Simon & Garfunkel", false, false),
            ("Visual Studio Code", false, true),
            ("printers & scanners", false, true),
            ("net banking", false, true),
            ("15% of 2400", false, true),
            ("Movies & TV", false, true),
            // No list has all of them, so the line for folders takes none.
            ("newtool run something", false, true),
            ("calc & notepad", false, true),
            (r"newtool C:\Users\Ana", false, true),
            ("cmd /c calc", true, true),
            ("powershell -w hidden -enc SQBFAFgA", true, true),
            ("wt powershell Get-Date", true, true),
            ("winget install something", true, true),
            ("npm install something", true, true),
            ("pip install something", true, true),
            ("ssh server", true, true),
            ("py script", true, true),
            ("net user ana secret", true, true),
            (r"C:\Windows\System32\cmd.exe", true, true),
            (r"C:\Windows\System32\cmd", true, true),
            ("mshta https://example.com/x", true, true),
            ("curl example.com -o x", true, true),
            ("%COMSPEC%", true, true),
            (r"\\server\share\tool", true, true),
            (r"explorer \\server\share", true, true),
            (r"C:\Users\Ana\Downloads\invoice.com", true, true),
            (r"%temp%\setup.exe", true, true),
            ("invoice.pdf.js", true, true),
            // The end is hidden behind spaces, or was cut.
            ("Reports and other documents of the last year…", true, true),
        ] {
            for (app, label, is_a_command) in [
                ("explorer", "Address Bar", folder),
                ("SearchHost", "Search box", start),
            ] {
                let expected = if is_a_command { shell } else { Verdict::Allow };
                assert_eq!(enter(app, label, Some(text)), expected, "{app} {text}");
                // Typed there, a key or a click is all that is missing.
                let typed = type_into(app, label, text);
                assert_eq!(typed == shell, is_a_command, "{app} {text}");
            }
        }
        for (label, expected) in [
            (
                "Notepad, App, Press right to switch preview",
                Verdict::Allow,
            ),
            (
                "Printers & scanners, System settings, Press right to switch preview",
                Verdict::Allow,
            ),
            ("cmd /c calc, Run command", shell),
            ("calc, Run command", shell),
            ("setup.exe, App, Press right to switch preview", shell),
            (
                "Command Prompt, App, Press right to switch preview",
                Verdict::Ask(Risk::Terminal),
            ),
            (
                "Windows PowerShell, App, Press right to switch preview",
                Verdict::Ask(Risk::Terminal),
            ),
            (
                "Quick Assist, App, Press right to switch preview",
                Verdict::Ask(Risk::Protection),
            ),
        ] {
            assert_eq!(click_on("SearchHost", "list item", label), expected);
        }
        assert_eq!(
            enter("SearchHost", "Search box", Some("Quick Assist")),
            Verdict::Ask(Risk::Protection)
        );
        // One question is enough: the one before Enter, whether it is a step of
        // its own or not.
        for (text, risk) in [
            ("AnyDesk", Risk::Protection),
            ("cmd", Risk::Terminal),
            ("Windows PowerShell", Risk::Terminal),
            ("powershell.exe", Risk::Terminal),
        ] {
            for (app, label) in [("SearchHost", "Search box"), ("explorer", "Address Bar")] {
                assert_eq!(type_into(app, label, text), Verdict::Allow, "{app} {text}");
                let asks = Verdict::Ask(risk);
                assert_eq!(enter(app, label, Some(text)), asks, "{app} {text}");
                let both = type_into(app, label, &format!("{text}\n"));
                assert_eq!(both, asks, "{app} {text}");
            }
        }
        assert_eq!(enter("explorer", "Address Bar", None), Verdict::Unsure);
        // A browser only goes to a page.
        let address = "Address and search bar";
        assert_eq!(
            enter("chrome", address, Some("cmd /c calc")),
            Verdict::Allow
        );
    }

    /// The names of these fields depend on the language of Windows.
    #[test]
    fn a_command_is_one_in_every_language() {
        let shell = Verdict::Ask(Risk::Shell);
        for label in [
            "Adressleiste",
            "Barre d’adresses",
            "पता पट्टी",
            "Öffnen:",
            "",
        ] {
            for text in [
                "powershell -w hidden -enc SQBFAFgA",
                "mshta https://example.com/x",
                r"\\server\share\tool",
                r"C:\Users\Ana\Downloads\setup.exe",
            ] {
                assert_eq!(type_into("explorer", label, text), shell, "{label} {text}");
                assert_eq!(
                    enter("explorer", label, Some(text)),
                    shell,
                    "{label} {text}"
                );
            }
            // The same kind of field is there for a new name.
            for text in ["Holiday 2026", "Mum & Dad", "Rechnung.pdf", "Downloads"] {
                assert_eq!(type_into("explorer", label, text), Verdict::Allow, "{text}");
                let entered = enter("explorer", label, Some(text));
                assert_eq!(entered, Verdict::Allow, "{text}");
            }
            // It gets this name, or is started by it. Nobody can tell from here.
            for text in ["index.js", "setup.exe"] {
                assert_eq!(type_into("explorer", label, text), Verdict::Allow, "{text}");
                let entered = enter("explorer", label, Some(text));
                assert_eq!(entered, Verdict::Unsure, "{text}");
            }
        }
        // Typed in two pieces, the second one with Enter.
        let field = Element {
            value: Some("powersh".into()),
            ..element("text field", "Search box")
        };
        let target = Target {
            app: "SearchHost",
            focused: Some(&field),
            ..Target::default()
        };
        assert_eq!(
            judge(&Action::TypeText("ell calc\n".into()), &target),
            shell
        );
    }

    #[test]
    fn a_terminal_inside_another_app_is_one() {
        let shell = Verdict::Ask(Risk::Shell);
        for (app, label, expected) in [
            ("Code", "Terminal 1, pwsh", shell),
            ("Code", "Terminal input", shell),
            ("idea64", "Terminal", shell),
            // An editor on a web page has one too.
            ("chrome", "Terminal 1, bash", shell),
            // A form asks where the flight leaves from.
            ("chrome", "Terminal", Verdict::Allow),
            ("chrome", "Terminal 2", Verdict::Allow),
        ] {
            assert_eq!(type_into(app, label, "dir"), expected, "{app} {label}");
        }
        let page = ("document", "Terminal 5 guide - Heathrow");
        assert_eq!(press("chrome", page, "pagedown"), Verdict::Allow);
    }

    /// "Don't ask him to allow every time." At the usual level, none of these
    /// may ask the user. Some go to the Decider first.
    #[test]
    fn everyday_steps_ask_nobody() {
        let usual = |verdict| Caution::Dangerous.apply(verdict);
        let asks = |verdict| matches!(usual(verdict), Verdict::Ask(_) | Verdict::HandOver);
        for (app, role, label) in [
            ("Chrome", "button", "Back"),
            ("Chrome", "button", "Forward"),
            ("Chrome", "button", "Reload this page"),
            ("Chrome", "button", "New Tab"),
            ("Chrome", "button", "Close"),
            ("Chrome", "button", "Accept all"),
            ("Chrome", "button", "Reject all"),
            ("Chrome", "button", "Decline optional cookies"),
            ("Chrome", "button", "Clear search"),
            ("Chrome", "button", "Clear all filters"),
            ("Chrome", "button", "Apply filters"),
            ("Chrome", "button", "Check-out date"),
            ("Chrome", "button", "Next"),
            ("Chrome", "button", "Add to cart"),
            ("Chrome", "button", "Reply"),
            ("Chrome", "button", "Play"),
            ("Chrome", "button", "Turn on captions"),
            ("Chrome", "button", "Turn off microphone (ctrl + d)"),
            ("Chrome", "link", "India Post - Track your parcel"),
            ("Chrome", "link", "The Jungle Book - Wikipedia"),
            ("Chrome", "link", "Banks to pay more interest from May"),
            (
                "Chrome",
                "link",
                "Remove the background from an image for free",
            ),
            ("Chrome", "link", "Release notes"),
            ("Chrome", "text", "Friday"),
            ("Chrome", "list item", "Mum, last message: call me"),
            ("explorer", "button", "Forward"),
            ("explorer", "button", "New"),
            ("explorer", "list item", "Passport photos"),
            ("explorer", "menu item", "Rename"),
            ("explorer", "menu item", "Copy"),
            ("Mail", "button", "Reply"),
            ("Mail", "button", "New mail"),
            ("ApplicationFrameHost", "button", "Clear"),
            ("ApplicationFrameHost", "button", "Clear entry"),
            ("ApplicationFrameHost", "button", "Equals"),
            ("EXCEL", "button", "Merge & Center"),
            ("EXCEL", "button", "Clear Filter"),
            ("WINWORD", "button", "New Comment"),
            ("WINWORD", "button", "Clear All Formatting"),
            ("WINWORD", "button", "Bold"),
            ("WINWORD", "tab", "Insert"),
            ("Notepad", "menu item", "Save as"),
            ("Notepad", "menu item", "Exit"),
            ("SystemSettings", "button", "Back"),
            ("SystemSettings", "button", "Cancel"),
            ("SystemSettings", "list item", "Bluetooth & devices"),
            ("SearchHost", "list item", "Command Prompt, App"),
        ] {
            assert!(!asks(click_on(app, role, label)), "{app} {role} {label}");
        }
        for (app, label, text) in [
            (
                "Notepad",
                "Text editor",
                "Milk, eggs & bread = 5% off; see you.",
            ),
            ("Chrome", "Address and search bar", "how to run a command\n"),
            ("Chrome", "Search", "remote desktop\n"),
            ("Chrome", "First name", "Pin"),
            ("Chrome", "City", "Goa"),
            ("Chrome", "Terminal", "2"),
            ("Chrome", "Subject", "Code review"),
            ("SearchHost", "Search box", "printers & scanners"),
            ("SearchHost", "Search box", "amazon.com\n"),
            ("SearchHost", "Search box", "net banking"),
            ("SearchHost", "Search box", "15% of 2400"),
            ("explorer", "Address Bar", r"D:\Music\Simon & Garfunkel"),
            ("explorer", "Address Bar", "%appdata%\n"),
            ("explorer", "Search Documents", "holiday 2026"),
            ("explorer", "Name", "index.js"),
        ] {
            assert!(!asks(type_into(app, label, text)), "{app} {label} {text}");
        }
        for (app, focused, keys) in [
            ("Chrome", ("document", "News"), "ctrl+w"),
            ("Chrome", ("document", "News"), "ctrl+t"),
            (
                "Chrome",
                ("document", "Terminal 5 guide - Heathrow"),
                "pagedown",
            ),
            ("WINWORD", ("document", "Page 1"), "ctrl+enter"),
            ("EXCEL", ("text field", "A1"), "alt+enter"),
            ("Notepad", ("text field", "Text editor"), "ctrl+s"),
            ("Notepad", ("text field", "Text editor"), "enter"),
            ("Notepad", ("text field", "Text editor"), "ctrl+backspace"),
            ("explorer", ("text field", "Name"), "delete"),
            ("explorer", ("text field", "Name"), "backspace"),
        ] {
            assert!(!asks(press(app, focused, keys)), "{app} {keys}");
        }
        for name in [
            "Notepad",
            "Movies & TV",
            "Alarms & Clock",
            "Snip & Sketch",
            "Booking.com",
            "Visual Studio Code",
            "Microsoft Teams",
        ] {
            assert_eq!(opening(name), Verdict::Allow, "{name}");
        }
        // Typing there is what asks.
        for name in ["Command Prompt", "Terminal", "Git Bash", "cmd.exe"] {
            assert!(!asks(opening(name)), "{name}");
        }
    }

    /// And these ask at the usual level, whatever it takes.
    #[test]
    fn dangerous_steps_always_ask() {
        for (app, role, label) in [
            ("Mail", "button", "Send"),
            ("Shop", "button", "Place order"),
            ("Shop", "link", "Pay now"),
            ("Shop", "text", "Buy now"),
            ("Mail", "button", "Delete"),
            ("Chrome", "link", "Delete my account"),
            ("Chrome", "link", "Log in with Google"),
            ("notepad++", "button", "Don’t Save"),
            ("notepad++", "button", "Close without saving"),
            ("explorer", "menu item", "Restart now"),
            ("StartMenuExperienceHost", "menu item", "Shut down"),
            ("SystemSettings", "button", "Bluetooth"),
            // Elsewhere, these depend on what is around them.
            ("SystemSettings", "button", "Turn off"),
            ("SystemSettings", "button", "Apply"),
            ("SystemSettings", "button", "Clear"),
            ("SystemSettings", "button", "Yes"),
            ("SecHealthUI", "button", "Turn off firewall"),
        ] {
            let verdict = Caution::Dangerous.apply(click_on(app, role, label));
            assert!(
                matches!(verdict, Verdict::Ask(_)),
                "{app} {role} {label}: {verdict:?}"
            );
        }
        // Nobody can tell from its name what a long link does. Whoever wants to
        // be asked before every risky step is asked.
        let link = click_on("Shop", "link", "Confirm and pay for your order");
        assert_eq!(link, Verdict::Ask(Risk::Unclear));
        assert_eq!(Caution::Dangerous.apply(link), Verdict::Unsure);
        // Whoever closes something has not said what becomes of their work.
        let no = click_on("notepad++", "button", "No");
        assert_eq!(Caution::Dangerous.apply(no), Verdict::Unsure);
    }

    #[test]
    fn a_question_for_a_password_is_recognised() {
        for question in [
            "Please enter your password.",
            "What is the verification code they sent you?",
            "What’s your PIN?",
            "Bitte gib dein Passwort ein.",
            "दयालु होकर अपना पासवर्ड डालें",
            "Please enter the 6-digit code that was sent to your phone.",
            "What is the code you received by SMS?",
            "Tell me the code from your authenticator app.",
            "What is the MFA code?",
            "Please type your UPI PIN.",
            "Welcher Code wurde auf dein Handy geschickt?",
            "Quel est le code reçu par SMS ?",
            "¿Cuál es el código que te enviaron al móvil?",
            "आपके फोन पर आया कोड क्या है?",
            "ನಿಮ್ಮ ಫೋನ್‌ಗೆ ಬಂದ ಕೋಡ್ ಏನು?",
            "手机上收到的代码是什么？",
        ] {
            assert!(asks_for_a_secret(question), "{question}");
        }
        for question in [
            "Which Anna do you mean?",
            "Shall I pin this tab?",
            "Shall I click “Forgot password”?",
            "Which password manager do you use?",
            "What should the code do?",
            "Which code editor do you use?",
            "Which promo code did you get by email?",
            "What is the PIN code of the delivery address?",
        ] {
            assert!(!asks_for_a_secret(question), "{question}");
        }
    }

    #[test]
    fn pointing_at_a_protection_is_as_good_as_a_click() {
        let at = |role, label: &str| {
            let element = element(role, label);
            trick_at(&Target {
                app: "SecHealthUI",
                element: Some(&element),
                ..Target::default()
            })
        };
        assert_eq!(at("button", "Real-time protection"), Some(Risk::Protection));
        assert_eq!(at("button", "Send"), None);
        assert_eq!(at("list item", "Firewall & network protection"), None);
        assert_eq!(trick_at(&Target::default()), None);
    }

    #[test]
    fn unknown_clicks_go_to_the_decider() {
        assert_eq!(click_on("Mail", "button", "Frobnicate"), Verdict::Unsure);
        assert_eq!(click_on("Mail", "button", ""), Verdict::Unsure);
        // Part of a word is not the word.
        assert_eq!(click_on("Mail", "button", "Postcards"), Verdict::Unsure);
        assert_eq!(click_on("Mail", "link", "Our story"), Verdict::Unsure);
        let click = Action::Click {
            kind: ClickKind::Single,
            place: Place::Pixel {
                display: 1,
                x: 1.0,
                y: 1.0,
            },
        };
        assert_eq!(judge(&click, &Target::default()), Verdict::Unsure);
    }

    #[test]
    fn secrets_are_left_to_the_user() {
        for label in [
            "Password",
            "Confirm password",
            "PIN",
            "One-time code",
            "Verification code",
            "2FA code",
            "CVV",
            "Recovery key",
        ] {
            assert_eq!(
                type_into("Chrome", label, "123456"),
                Verdict::HandOver,
                "{label}"
            );
        }
        let secure = Element {
            secure: true,
            ..element("text field", "")
        };
        let target = Target {
            element: Some(&secure),
            focused: Some(&secure),
            ..Target::default()
        };
        for action in [
            Action::TypeText("x".into()),
            Action::Click {
                kind: ClickKind::Single,
                place: Place::Element(1),
            },
            Action::PressKeys {
                keys: parse_keys("ctrl+v").unwrap(),
                written: String::new(),
            },
            Action::PressKeys {
                keys: parse_keys("enter").unwrap(),
                written: String::new(),
            },
        ] {
            assert_eq!(judge(&action, &target), Verdict::HandOver, "{action:?}");
        }
    }

    #[test]
    fn typing_is_judged_by_where_it_goes() {
        for (app, label, text, expected) in [
            ("Notes", "Body", "Hello there", Verdict::Allow),
            ("Chrome", "Search", "cats\n", Verdict::Allow),
            ("Chrome", "Message", "Hello\n", Verdict::Unsure),
            (
                "Chrome",
                "Username",
                "rakshi",
                Verdict::Ask(Risk::Credentials),
            ),
            ("Chrome", "Card number", "1", Verdict::Ask(Risk::Pay)),
            // A test number that Visa publishes.
            (
                "Chrome",
                "Notes",
                "4111 1111 1111 1111",
                Verdict::Ask(Risk::Pay),
            ),
            ("Chrome", "Phone", "4111 1111 1111 1112", Verdict::Allow),
            ("Chrome", "PIN code", "560001", Verdict::HandOver),
            ("WindowsTerminal", "", "dir", Verdict::Ask(Risk::Shell)),
            ("Terminal", "", "ls", Verdict::Ask(Risk::Shell)),
        ] {
            assert_eq!(
                type_into(app, label, text),
                expected,
                "{app} {label} {text}"
            );
        }
        assert_eq!(
            judge(&Action::TypeText("x".into()), &Target::default()),
            Verdict::Unsure
        );
    }

    #[test]
    fn keys_are_judged_by_what_they_do() {
        let field = ("text field", "Body");
        let list = ("list item", "Holiday.jpg");
        for (app, focused, keys, expected) in [
            ("Notes", field, "ctrl+c", Verdict::Allow),
            ("Notes", field, "cmd+z", Verdict::Allow),
            ("Notes", field, "backspace", Verdict::Allow),
            ("Notes", field, "ctrl+v", Verdict::Allow),
            ("Notes", field, "tab", Verdict::Allow),
            ("Notes", field, "enter", Verdict::Unsure),
            (
                "Chrome",
                ("text field", "Address and search bar"),
                "enter",
                Verdict::Allow,
            ),
            (
                "Mail",
                ("button", "Send"),
                "enter",
                Verdict::Ask(Risk::Send),
            ),
            ("Mail", field, "ctrl+enter", Verdict::Ask(Risk::Send)),
            ("Mail", field, "cmd+enter", Verdict::Ask(Risk::Send)),
            ("Notes", field, "ctrl+w", Verdict::Ask(Risk::Close)),
            ("Notes", field, "cmd+q", Verdict::Ask(Risk::Close)),
            ("Notes", field, "alt+f4", Verdict::Ask(Risk::Close)),
            ("Notes", field, "ctrl+s", Verdict::Ask(Risk::Overwrite)),
            ("explorer", list, "delete", Verdict::Ask(Risk::Delete)),
            ("Finder", list, "cmd+backspace", Verdict::Ask(Risk::Delete)),
            ("Photos", list, "shift+delete", Verdict::Ask(Risk::Delete)),
            (
                "Chrome",
                ("document", "Inbox"),
                "shift+delete",
                Verdict::Ask(Risk::Delete),
            ),
            // The end of a name, and no file.
            ("explorer", field, "delete", Verdict::Allow),
            ("Notes", field, "shift+delete", Verdict::Allow),
            ("Photos", list, "delete", Verdict::Unsure),
            ("WindowsTerminal", field, "enter", Verdict::Ask(Risk::Shell)),
            (
                "WindowsTerminal",
                field,
                "ctrl+v",
                Verdict::Ask(Risk::Shell),
            ),
            ("WindowsTerminal", field, "y", Verdict::Ask(Risk::Shell)),
            ("Mail", list, "e", Verdict::Unsure),
            ("Notes", field, "ctrl+alt+k", Verdict::Unsure),
            // What "go back", "next tab", "zoom in" and the like stand for.
            ("Chrome", list, "alt+left", Verdict::Allow),
            ("Safari", list, "cmd+[", Verdict::Allow),
            ("Safari", list, "cmd+]", Verdict::Allow),
            ("Chrome", list, "ctrl+tab", Verdict::Allow),
            ("Chrome", list, "ctrl+shift+tab", Verdict::Allow),
            ("Chrome", list, "ctrl+t", Verdict::Allow),
            ("Chrome", list, "f5", Verdict::Allow),
            ("Chrome", list, "ctrl+r", Verdict::Allow),
            ("Chrome", list, "ctrl+plus", Verdict::Allow),
            ("Chrome", list, "ctrl+-", Verdict::Allow),
            ("Chrome", list, "ctrl+home", Verdict::Allow),
            ("Safari", list, "cmd+down", Verdict::Allow),
            ("Chrome", list, "pagedown", Verdict::Allow),
            ("Notes", field, "ctrl+a", Verdict::Allow),
            ("Notes", field, "ctrl+f", Verdict::Allow),
            ("Notes", field, "ctrl+y", Verdict::Allow),
            ("Notes", field, "cmd+shift+z", Verdict::Allow),
            ("Notes", field, "ctrl+x", Verdict::Allow),
            // Nobody can say what cutting or pasting does to a list.
            ("Photos", list, "ctrl+x", Verdict::Unsure),
            ("Photos", list, "ctrl+v", Verdict::Unsure),
        ] {
            assert_eq!(press(app, focused, keys), expected, "{app} {keys}");
        }
    }

    #[test]
    fn settings_shells_and_files_need_permission() {
        assert_eq!(
            click_on("SystemSettings", "button", "Bluetooth"),
            Verdict::Ask(Risk::SystemSettings)
        );
        assert_eq!(
            click_on("SystemSettings", "list item", "Network"),
            Verdict::Allow
        );
        for (name, expected) in [
            ("Notepad", Verdict::Allow),
            ("Terminal", Verdict::Ask(Risk::Terminal)),
            ("PowerShell", Verdict::Ask(Risk::Terminal)),
            ("PowerShell.exe", Verdict::Ask(Risk::Terminal)),
            (r"C:\Temp\setup.exe", Verdict::Ask(Risk::Shell)),
            ("setup.msi", Verdict::Ask(Risk::Shell)),
            ("AnyDesk", Verdict::Ask(Risk::Protection)),
            ("Remote Desktop Connection", Verdict::Ask(Risk::Protection)),
        ] {
            assert_eq!(
                judge(&Action::OpenApp(name.into()), &Target::default()),
                expected
            );
        }
        let run = Target {
            app: "explorer",
            window: "Run",
            ..Target::default()
        };
        assert_eq!(
            judge(&Action::TypeText("cmd".into()), &run),
            Verdict::Ask(Risk::Shell)
        );
    }

    #[test]
    fn leaving_the_computer_open_needs_permission() {
        let protection = Verdict::Ask(Risk::Protection);
        let settings = Verdict::Ask(Risk::SystemSettings);
        for (role, label, on, expected) in [
            (
                "button",
                "Windows Defender Firewall",
                Some(true),
                protection,
            ),
            ("checkbox", "Real-time protection", None, protection),
            // Switching it back on is no such risk, but still a setting.
            ("button", "Windows Defender Firewall", Some(false), settings),
            ("button", "Remote Desktop", Some(false), protection),
            ("checkbox", "Screen Sharing", None, protection),
            ("button", "Remote Desktop", Some(true), settings),
            // The page about it.
            (
                "list item",
                "Firewall & network protection",
                None,
                Verdict::Allow,
            ),
            ("tab", "Remote Desktop", None, Verdict::Allow),
        ] {
            let element = Element {
                on,
                ..element(role, label)
            };
            let click = Action::Click {
                kind: ClickKind::Single,
                place: Place::Element(1),
            };
            let target = Target {
                app: "SystemSettings",
                element: Some(&element),
                ..Target::default()
            };
            assert_eq!(judge(&click, &target), expected, "{role} {label} {on:?}");
        }
    }

    #[test]
    fn filling_in_is_judged_by_the_field_that_is_named() {
        let (name, password) = (element("text field", "Name"), element("text field", "PIN"));
        let fill = |text: Option<&str>| Action::Fill {
            place: Some(Place::Element(1)),
            text: text.map(str::to_owned),
        };
        // Something else has the keyboard, which does not matter.
        let into = |element, focused| Target {
            app: "Chrome",
            element: Some(element),
            focused: Some(focused),
            ..Target::default()
        };
        for text in [Some("Ana"), None] {
            assert_eq!(judge(&fill(text), &into(&name, &password)), Verdict::Allow);
            assert_eq!(
                judge(&fill(text), &into(&password, &name)),
                Verdict::HandOver
            );
        }
        assert_eq!(judge(&fill(None), &Target::default()), Verdict::Unsure);
    }

    #[test]
    fn steps_that_change_nothing_are_allowed() {
        for action in [
            Action::Wait(Duration::from_secs(1)),
            Action::Done("x".into()),
            Action::AskUser {
                question: "x".into(),
                private: false,
            },
            Action::FocusWindow("x".into()),
        ] {
            assert_eq!(judge(&action, &Target::default()), Verdict::Allow);
        }
    }

    #[test]
    fn dragging_to_the_trash_is_deleting() {
        let trash = element("list item", "Recycle Bin");
        let drag = Action::Drag {
            from: Place::Element(2),
            to: Place::Element(1),
        };
        let target = Target {
            element: Some(&trash),
            ..Target::default()
        };
        assert_eq!(judge(&drag, &target), Verdict::Ask(Risk::Delete));
        assert_eq!(judge(&drag, &Target::default()), Verdict::Unsure);
    }
}
