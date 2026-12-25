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
    SystemSettings,
    /// Switches off something that keeps the computer safe, or lets others
    /// into it.
    Protection,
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
    /// computer itself. Closing a window and saving a file are not.
    #[must_use]
    pub const fn is_dangerous(self) -> bool {
        match self {
            Self::Send
            | Self::Delete
            | Self::Pay
            | Self::Credentials
            | Self::SystemSettings
            | Self::Protection
            | Self::Shell => true,
            Self::Close | Self::Overwrite | Self::Unclear => false,
        }
    }

    /// Whether a guide shows such a step only after the user has said yes.
    /// These are what people are talked into who believe a page or a caller.
    pub(crate) const fn is_a_common_trick(self) -> bool {
        matches!(self, Self::Shell | Self::Protection)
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
            Self::SystemSettings => "this may change how your computer is set up",
            Self::Protection => {
                "this may switch off something that protects your computer, or let others into it"
            }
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
        | Action::AskUser(_)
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
    // Web pages build buttons out of plain text. A word or two that promise
    // something risky are more likely one of those than a piece of reading.
    if element.role == "text"
        && words(&element.label).split(' ').count() <= 2
        && let Some(risk) = risk_of(&element.label)
    {
        return Verdict::Ask(risk);
    }
    match element.role {
        "text field" | "combo box" | "column header" | "tab" | "text" => return Verdict::Allow,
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
    if let Some(risk) = risk {
        return Verdict::Ask(risk);
    }
    if is_settings(target) {
        return if element.role == "link" {
            Verdict::Allow
        } else {
            Verdict::Ask(Risk::SystemSettings)
        };
    }
    if element.role == "button" && is_any(&element.label, HARMLESS_BUTTONS) {
        return Verdict::Allow;
    }
    Verdict::Unsure
}

fn typing(text: &str, target: &Target) -> Verdict {
    if is_terminal(target) {
        return Verdict::Ask(Risk::Shell);
    }
    let Some(focused) = target.focused else {
        return Verdict::Unsure;
    };
    if focused.secure || names_a_secret(&focused.label) {
        return Verdict::HandOver;
    }
    if contains_any(&focused.label, PAYMENT_FIELDS) || has_card_number(text) {
        return Verdict::Ask(Risk::Pay);
    }
    if contains_any(&focused.label, ACCOUNT_FIELDS) {
        return Verdict::Ask(Risk::Credentials);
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

    match rest {
        // Only modifiers. The Windows key opens the Start menu.
        None => Verdict::Allow,
        Some(F(4)) if holds(Alt) || holds(Control) => Verdict::Ask(Risk::Close),
        Some(Char('w' | 'q')) if command => Verdict::Ask(Risk::Close),
        // Run, the menu for administrators, Settings and lock on Windows.
        // They are ordinary shortcuts on a Mac, so asking there costs little.
        Some(Char('r' | 'x')) if holds(Meta) && cfg!(windows) => Verdict::Ask(Risk::Shell),
        Some(Char('i' | 'l')) if holds(Meta) && cfg!(windows) => Verdict::Ask(Risk::SystemSettings),
        Some(Enter) if command || holds(Alt) => Verdict::Ask(Risk::Send),
        Some(Enter) => enter(target),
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

fn opening(name: &str) -> Verdict {
    let looks_like_a_file = name.contains(['/', '\\'])
        || [
            ".exe", ".bat", ".cmd", ".ps1", ".msi", ".sh", ".app", ".command",
        ]
        .iter()
        .any(|end| name.to_lowercase().trim_end().ends_with(end));
    if looks_like_a_file || is_any(name, TERMINALS) {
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

fn is_text(target: &Target) -> bool {
    target
        .focused
        .is_some_and(|focused| ["text field", "document", "combo box"].contains(&focused.role))
}

fn is_terminal(target: &Target) -> bool {
    is_any(target.app, TERMINALS)
        // The Run dialog on Windows.
        || (is_any(target.app, FILE_MANAGERS) && words(target.window) == "run")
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
fn is_any(text: &str, list: &[&str]) -> bool {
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
            "check out",
            "place order",
            "place your order",
            "order now",
            "complete order",
            "confirm order",
            "subscribe",
            "donate",
            "transfer",
            "bid",
            "book",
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
            "clear",
            "empty",
            "uninstall",
            "reset",
            "format disk",
            "format drive",
            "wipe",
            "destroy",
            "don t save",
            "archive",
            "unsubscribe",
            "block",
            "unfriend",
            "leave",
        ],
    ),
    (
        Risk::Send,
        &[
            "send",
            "post",
            "submit",
            "publish",
            "reply",
            "reply all",
            "forward",
            "tweet",
            "repost",
            "share",
            "comment",
            "apply",
            "sign document",
            "sign and send",
            "invite",
            "call",
            "upload",
            "rsvp",
            "accept",
            "decline",
            "approve",
            "reject",
            "merge",
            "deploy",
            "release",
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
        Risk::Close,
        &[
            "close",
            "quit",
            "exit",
            "sign out",
            "log out",
            "logout",
            "shut down",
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
        &[
            "turn off",
            "turn on",
            "disable",
            "enable",
            "install",
            "update now",
        ],
    ),
    (
        Risk::Shell,
        &["run", "execute", "run as administrator", "open terminal"],
    ),
    // These answer a question that only the text around them asks.
    (
        Risk::Unclear,
        &[
            "ok", "yes", "confirm", "agree", "allow", "i agree", "continue", "proceed", "finish",
        ],
    ),
];

const HARMLESS_BUTTONS: &[&str] = &[
    "back",
    "next",
    "previous",
    "cancel",
    "no",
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

const SEARCH_FIELDS: &[&str] = &["search", "find", "address", "address bar", "url", "filter"];

const FILE_MANAGERS: &[&str] = &["explorer", "finder"];

const TERMINALS: &[&str] = &[
    "windowsterminal",
    "windows terminal",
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

    use sky_platform::{Rect, parse_keys};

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
            secure: false,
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
            ("Reply all", Risk::Send),
            ("Publish…", Risk::Send),
            ("Delete", Risk::Delete),
            ("Delete 3 items", Risk::Delete),
            ("Move to Trash", Risk::Delete),
            ("Empty Recycle Bin", Risk::Delete),
            ("Don’t Save", Risk::Delete),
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
            ("Shut down", Risk::Close),
            ("Save", Risk::Overwrite),
            ("Replace the file", Risk::Overwrite),
            ("Turn off notifications", Risk::SystemSettings),
            ("Turn off firewall", Risk::Protection),
            ("Uninstall antivirus", Risk::Protection),
            ("Buy antivirus", Risk::Pay),
            ("Install", Risk::SystemSettings),
            ("Run as administrator", Risk::Shell),
            ("OK", Risk::Unclear),
            ("Yes", Risk::Unclear),
            ("Continue", Risk::Unclear),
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
            ("text", "Please delete my account"),
            ("text", "Friday"),
            ("text", ""),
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
            ("Terminal", Verdict::Ask(Risk::Shell)),
            ("PowerShell", Verdict::Ask(Risk::Shell)),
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
            Action::AskUser("x".into()),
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
