//! The safety gate. Every step passes through here before anything happens.
//!
//! These rules come first. Steps they cannot place go to the Decider model,
//! which can only allow or ask. It can never overrule a rule.

use serde::{Deserialize, Serialize};
use sky_platform::{Element, Key, asks_for_a_code, names_a_secret, without_harmless_codes};

use crate::{
    action::{Action, ClickKind},
    digits::{digit_named, digits_in},
};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    Send,
    Delete,
    /// Nobody can bring it back.
    Erase,
    Pay,
    Credentials,
    Close,
    /// Ends the work in every open app.
    PowerOff,
    SystemSettings,
    /// Something in the settings of the computer, and its label does not say what.
    SomeSetting,
    /// Switches off something that keeps the computer safe, or lets others
    /// into it.
    Protection,
    /// Opens a window for commands, without a command.
    Terminal,
    Shell,
    Overwrite,
    /// Nobody could say that it is harmless.
    Unclear,
    /// The model that could say so did not answer.
    Unchecked,
    /// It sends something or runs a command, and the user has not asked for that. A page or
    /// a mail may have.
    NotAsked,
}

/// How often the user wants to be asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Caution {
    /// Before every step that may be risky, and when nobody can tell.
    #[default]
    Always,
    /// Only before paying, signing in, shutting down, giving up protection and deleting
    /// something for good.
    Essentials,
    /// Only before steps that are hard to take back: see
    /// [`Risk::is_dangerous`].
    Dangerous,
    /// Only before it costs money.
    Never,
}

/// What [`Caution::Essentials`] asks about as well, if the user wants that. What is
/// essential has no switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Asks {
    pub send: bool,
    pub delete: bool,
    pub close: bool,
    pub shell: bool,
}

impl Asks {
    /// What a risk that the rules have found means for somebody who only wants to be asked
    /// about the essentials.
    const fn of(self, risk: Risk) -> Verdict {
        match risk {
            Risk::Pay
            | Risk::Credentials
            | Risk::PowerOff
            | Risk::Protection
            | Risk::Erase
            | Risk::NotAsked => Verdict::Ask(risk),
            Risk::Send if self.send => Verdict::Ask(risk),
            Risk::Delete if self.delete => Verdict::Ask(risk),
            Risk::Close if self.close => Verdict::Ask(risk),
            Risk::Shell if self.shell => Verdict::Ask(risk),
            // Only a model can tell whether the user wants it, or what it does.
            Risk::Send
            | Risk::Delete
            | Risk::Shell
            | Risk::SomeSetting
            | Risk::Unclear
            | Risk::Unchecked => Verdict::Unsure,
            Risk::Close | Risk::SystemSettings | Risk::Terminal | Risk::Overwrite => Verdict::Allow,
        }
    }
}

impl Caution {
    /// What the rules' verdict means for this user. Passwords and codes are
    /// left to the user at every level, and nothing is ever paid without asking.
    #[must_use]
    pub fn apply(self, asks: Asks, verdict: Verdict) -> Verdict {
        match (self, verdict) {
            (_, Verdict::HandOver) => Verdict::HandOver,
            (_, Verdict::Ask(Risk::Pay)) => Verdict::Ask(Risk::Pay),
            (Self::Always, verdict) => verdict,
            (Self::Essentials, Verdict::Ask(risk)) => asks.of(risk),
            (Self::Essentials, verdict) => verdict,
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
    pub(crate) const ALL: [Self; 16] = [
        Self::Send,
        Self::Delete,
        Self::Erase,
        Self::Pay,
        Self::Credentials,
        Self::Close,
        Self::PowerOff,
        Self::SystemSettings,
        Self::SomeSetting,
        Self::Protection,
        Self::Terminal,
        Self::Shell,
        Self::Overwrite,
        Self::Unclear,
        Self::Unchecked,
        Self::NotAsked,
    ];

    /// The one with this [`reason`](Self::reason).
    pub(crate) fn of(reason: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|risk| risk.reason() == reason)
    }

    /// Whether a spoken yes can allow it, together with a number that only somebody at
    /// the screen can read. What cannot be undone, costs money, opens an account or
    /// takes away protection needs a hand at the computer. So does what nobody can tell:
    /// it may be one of these.
    pub(crate) const fn can_be_allowed_aloud(self) -> bool {
        match self {
            Self::Send | Self::Close | Self::SystemSettings | Self::Overwrite => true,
            Self::Delete
            | Self::Erase
            | Self::NotAsked
            | Self::Pay
            | Self::Credentials
            | Self::PowerOff
            | Self::SomeSetting
            | Self::Protection
            | Self::Terminal
            | Self::Shell
            | Self::Unclear
            | Self::Unchecked => false,
        }
    }

    /// Costs money, destroys something, reaches other people or changes the
    /// computer itself. Closing a window, saving a file and opening a terminal
    /// do not: whatever is typed there is a risk of its own.
    #[must_use]
    pub const fn is_dangerous(self) -> bool {
        match self {
            Self::Send
            | Self::Delete
            | Self::Erase
            | Self::NotAsked
            | Self::Pay
            | Self::Credentials
            | Self::PowerOff
            | Self::SystemSettings
            | Self::SomeSetting
            | Self::Protection
            | Self::Shell => true,
            Self::Close | Self::Terminal | Self::Overwrite | Self::Unclear | Self::Unchecked => {
                false
            }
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
        matches!(
            self,
            Self::Close | Self::SystemSettings | Self::SomeSetting | Self::Overwrite
        )
    }

    /// Completes "Sky-Dev asks first because …".
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Send => "this may send or publish something",
            Self::Delete => "this may delete something",
            Self::Erase => "this deletes something, and nobody can bring it back",
            Self::NotAsked => {
                "this sends something or runs a command, and you have not asked for that"
            }
            Self::Pay => "this may cost money",
            Self::Credentials => "this may sign in or use your account details",
            Self::Close => "this may close something, and unsaved work could be lost",
            Self::PowerOff => {
                "this may end running programs or restart the computer, and unsaved work could be lost"
            }
            Self::SystemSettings => "this may change how your computer is set up",
            Self::SomeSetting => {
                "this may change or delete something on your computer, and its name does not say what"
            }
            Self::Protection => {
                "this may switch off something that protects your computer, or let others into it"
            }
            Self::Terminal => "this opens a window for commands to your computer",
            Self::Shell => "this may run a command on your computer",
            Self::Overwrite => "this may replace a file or saved work",
            Self::Unclear => "it is not clear what this will do",
            Self::Unchecked => {
                "the Decider model did not answer. Check it in the settings, under Providers & models"
            }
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
    /// A list to choose from is open somewhere in the window.
    pub unfolded: bool,
}

#[must_use]
pub fn judge(action: &Action, target: &Target) -> Verdict {
    match look_at(action, target) {
        Verdict::Ask(Risk::Delete) if is_for_good(action, target) => Verdict::Ask(Risk::Erase),
        Verdict::Ask(Risk::Shell) => Verdict::Ask(what_it_runs(action, target)),
        verdict => verdict,
    }
}

/// Whether nobody can bring back what a step deletes: it does not go to the trash.
fn is_for_good(action: &Action, target: &Target) -> bool {
    const FOR_GOOD: &[&str] = &[
        "permanently",
        "forever",
        "for good",
        "empty",
        "erase",
        "wipe",
        "destroy",
        "format",
        "factory reset",
        "reset this pc",
        "reset to factory",
        "partition",
        "account",
    ];
    match action {
        // Without Shift, the files go to the trash.
        Action::PressKeys { keys, .. } if keys.contains(&Key::Delete) => keys.contains(&Key::Shift),
        _ => {
            let label = target
                .element
                .or(target.focused)
                .map(|it| it.label.as_str());
            contains_any(label.unwrap_or_default(), FOR_GOOD)
                || contains_any(target.window, &["delete permanently", "permanently delete"])
        }
    }
}

/// Some commands do what is asked about anywhere else as well.
fn what_it_runs(action: &Action, target: &Target) -> Risk {
    let typed = match action {
        Action::TypeText(text) => Some(text.as_str()),
        Action::Fill { text, .. } => text.as_deref(),
        // A terminal has everything in it that was written so far.
        _ => target
            .focused
            .and_then(|line| line.value.as_deref())
            .and_then(|value| value.lines().rfind(|line| !line.trim().is_empty())),
    };
    let command = format!(" {} ", typed.unwrap_or_default().to_lowercase());
    let runs = |names: &[&str]| names.iter().any(|name| command.contains(name));
    // "format c:", and not "npm run format".
    let formats = command
        .split_once(" format ")
        .is_some_and(|(_, rest)| rest.trim_start().chars().nth(1) == Some(':'));
    if runs(&[
        "shutdown",
        "restart-computer",
        "stop-computer",
        "logoff",
        " reboot",
        " halt ",
    ]) {
        Risk::PowerOff
    } else if formats
        || runs(&[
            " rm ",
            "rmdir ",
            " rd /",
            " del ",
            "remove-item",
            "format-volume",
            "diskpart",
            "mkfs",
            "diskutil erase",
            "cipher /w",
            " dd ",
        ])
    {
        Risk::Erase
    } else if runs(&[
        "advfirewall",
        "mppreference",
        "netfirewall",
        "spctl",
        "csrutil",
        "reg add",
        "icacls",
    ]) {
        Risk::Protection
    } else {
        Risk::Shell
    }
}

/// Whether a step does no more than confirm what was asked just before it: "OK", "Yes, I
/// am sure", or Enter.
pub(crate) fn is_a_confirmation(action: &Action, target: &Target) -> bool {
    const SAYS_YES: &[&str] = &[
        "ok",
        "yes",
        "confirm",
        "continue",
        "proceed",
        "next",
        "done",
        "submit",
        "finish",
        "sure",
        "anyway",
        "agree",
        "accept",
        "हाँ",
        "ठीक",
        "जारी",
        "ಹೌದು",
        "ಸರಿ",
        "ಮುಂದುವರಿಸಿ",
    ];
    match action {
        Action::PressKeys { keys, .. } => keys.as_slice() == [Key::Enter],
        Action::Click {
            kind: ClickKind::Single,
            ..
        } => target.element.is_some_and(|element| {
            let count = element.label.split_whitespace().count();
            count <= LONGEST_BUTTON && contains_any(&element.label, SAYS_YES)
        }),
        _ => false,
    }
}

fn look_at(action: &Action, target: &Target) -> Verdict {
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
        return if is_terminal(target) || is_an_inner_terminal(target.app, element) {
            Verdict::Ask(Risk::Shell)
        } else {
            Verdict::Allow
        };
    }
    // The Start menu offers to run what was typed there.
    if is_any(target.app, START_MENUS) && !contains_any(&element.label, &["see web results"]) {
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
    if is_a_run_box(target) && is_any(&element.label, &["ok"]) {
        return Verdict::Ask(Risk::Shell);
    }
    if ends_all_work(element, target) {
        return Verdict::Ask(Risk::PowerOff);
    }
    // Its buttons are called "Clear" and "Delete".
    if is_any(target.app, CALCULATORS)
        || is_any(target.app, &["applicationframehost"]) && is_any(target.window, CALCULATORS)
    {
        return Verdict::Allow;
    }
    let label = words(&element.label);
    let count = label.split(' ').count();
    // Windows calls the buttons of a title bar "Close Settings".
    let name = label
        .strip_suffix(&words(target.window))
        .map_or(label.as_str(), str::trim_end);
    match element.role {
        "text field" | "combo box" | "column header" | "tab" => return Verdict::Allow,
        // Web pages build buttons out of plain text. A word or two that promise
        // something risky are more likely one of those than a piece of reading.
        // The Decider can tell about others, also in languages that the rules do
        // not know, and a paragraph is no button.
        "text" => {
            let risk = risk_of(&element.label);
            let there = risk.and_then(|risk| in_the_settings(element, name, Some(risk), target));
            return match there.or(risk) {
                Some(risk) if count <= 2 => Verdict::Ask(risk),
                _ if count <= LONGEST_BUTTON => Verdict::Unsure,
                _ => Verdict::Allow,
            };
        }
        // In the settings, a page and the entry of a list to choose from are of
        // the same kind.
        "list item" if is_settings(target) && kind == ClickKind::Single => {
            return if target.unfolded && is_windows_security(target) {
                Verdict::Ask(Risk::Protection)
            } else if target.unfolded {
                Verdict::Ask(Risk::SystemSettings)
            } else {
                Verdict::Unsure
            };
        }
        // Their labels are the user's own content, such as the subject of an
        // email, so words in them say nothing. A double click opens them. Some
        // menus of a web page are lists as well.
        "list item" | "row" | "tree item" | "document" => {
            let is_an_order = element.role == "list item"
                && count < SHORTEST_TITLE
                && risk_of(&element.label).is_some_and(Risk::is_dangerous)
                && !is_any(target.app, FILE_MANAGERS);
            return if kind == ClickKind::Single && !is_an_order {
                Verdict::Allow
            } else {
                Verdict::Unsure
            };
        }
        _ => {}
    }
    if is_any(&element.label, &["format"])
        && (is_any(target.app, FILE_MANAGERS) || is_settings(target))
    {
        return Verdict::Ask(Risk::Delete);
    }
    if is_any(&element.label, &["bin", "register"]) && element.role != "link" {
        return Verdict::Ask(if is_any(&element.label, &["bin"]) {
            Risk::Delete
        } else {
            Risk::Credentials
        });
    }
    let is_link = element.role == "link";
    let risk = risk_of(&element.label).map(|risk| match risk {
        // Undo brings it back.
        Risk::Delete
            if is_any(target.app, OFFICE)
                && !contains_any(&label, &["discard", "don t save", "without saving"]) =>
        {
            Risk::Unclear
        }
        // Some shops call the last button of a purchase only "Submit".
        Risk::Send if contains_any(target.window, CHECKOUTS) => Risk::Pay,
        // "Accept" lets somebody in there.
        Risk::Unclear if contains_any(target.app, WAYS_IN_APPS) => Risk::Protection,
        // It shows what is in there.
        Risk::Delete if is_link && ["bin", "trash"].contains(&label.as_str()) => Risk::Unclear,
        risk => risk,
    });
    // A page about a virus scanner switches nothing off, and neither does someone
    // who buys one. But this is how people get an app that lets others in.
    let is_a_page = is_link
        && (risk.is_none() || count >= SHORTEST_TITLE)
        && !contains_any(&label, WAYS_IN_APPS);
    if opens_the_computer(element) && risk != Some(Risk::Pay) && !is_a_page {
        return Verdict::Ask(Risk::Protection);
    }
    if let Some(risk) = in_the_settings(element, name, risk, target) {
        return Verdict::Ask(risk);
    }
    match risk {
        // A longer link is mostly the title of a page, such as "Buy a used car
        // without regrets".
        Some(risk) if !is_link || count < SHORTEST_TITLE => Verdict::Ask(risk),
        Some(_) => Verdict::Ask(Risk::Unclear),
        None if is_settings(target) || is_harmless(element, name) => Verdict::Allow,
        None => Verdict::Unsure,
    }
}

/// Whether a click that the rules know nothing about can only open something: a link with
/// words that they can read, or a button of the taskbar. For whoever is only asked about the
/// essentials, so nobody else has to look at it.
pub fn only_leads_somewhere(action: &Action, target: &Target) -> bool {
    let (Action::Click { kind, .. }, Some(element)) = (action, target.element) else {
        return false;
    };
    let can_be_read = element.label.is_ascii() && element.label.contains(char::is_alphabetic);
    let is_a_link = element.role == "link"
        && !contains_any(target.window, CHECKOUTS)
        && !contains_any(target.app, WAYS_IN_APPS);
    let is_in_the_taskbar = element.role == "button"
        && is_any(target.app, FILE_MANAGERS)
        && contains_any(
            &element.label,
            &["running window", "running windows", "pinned"],
        );
    *kind == ClickKind::Single && can_be_read && (is_a_link || is_in_the_taskbar)
}

fn is_harmless(element: &Element, name: &str) -> bool {
    element.role == "button" && HARMLESS_BUTTONS.contains(&name)
}

/// What a control in the settings of the computer does, where that is something else than
/// anywhere else. `risk` is what its label promises, and `name` is the label without the
/// title of the window.
fn in_the_settings(
    element: &Element,
    name: &str,
    risk: Option<Risk>,
    target: &Target,
) -> Option<Risk> {
    if !is_settings(target) || name == "close" {
        return None;
    }
    let says = |names: &[&str]| contains_any(&element.label, names);
    let is_link = element.role == "link";
    let is_a_title = is_link && name.split(' ').count() >= SHORTEST_TITLE;
    // "Restart apps" is also the name of a setting, and nothing restarts then.
    let is_a_switch = element.on.is_some();
    let may_let_something_in = || {
        let depends = risk == Some(Risk::Unclear) && !says(&["enable", "turn on"]);
        // What was found to be dangerous is back then. The button in the title bar is called
        // "Restore Windows Security".
        let brings_back = says(&["start actions"]) || is_any(&element.label, &["restore"]);
        element.on == Some(true) || depends || brings_back
    };
    match risk {
        _ if !is_a_switch && !is_a_title && (says(ENDS_WORK) || is_any(name, &["exit"])) => {
            Some(Risk::PowerOff)
        }
        _ if is_link => None,
        _ if is_windows_security(target) && may_let_something_in() => Some(Risk::Protection),
        _ if is_harmless(element, name) => None,
        // Whatever was there is lost.
        _ if says(&["clean now", "clean up"]) => Some(Risk::Delete),
        _ if is_any(target.app, &["disk utility"]) && says(&["apply", "partition"]) => {
            Some(Risk::Delete)
        }
        Some(Risk::Unclear) if is_a_switch || says(CLEAR_IN_SETTINGS) => Some(Risk::SystemSettings),
        Some(Risk::Unclear) if says(&["allow"]) => Some(Risk::Protection),
        Some(Risk::Unclear) if says(&["reset", "clear"]) => Some(Risk::Delete),
        // What "Yes" and "Continue" confirm, only the text beside them says.
        Some(Risk::Unclear) => Some(Risk::SomeSetting),
        // It has the name of what it switches. "Save" and "Install" change something as well.
        None | Some(Risk::Close | Risk::Overwrite) => Some(Risk::SystemSettings),
        risk => risk,
    }
}

/// Whether a click ends the work in every app, or in one that is not asked for
/// it. The Start menu and the menu of the apple only say "Restart".
fn ends_all_work(element: &Element, target: &Target) -> bool {
    let is_of_the_system = is_any(target.app, START_MENUS)
        || is_any(target.app, &["loginwindow"])
        // "Log Out Ana Ruiz…" is there in front of every app.
        || element.role == "menu item" && element.label.ends_with(['…', '.']);
    let has = |names: &[&str]| contains_any(&element.label, names);
    has(&["force quit", "end task"])
        || is_of_the_system && has(&["restart", "sign out", "log out"])
        || element.role == "menu item" && is_any(&element.label, &["restart"])
        || element.role == "menu item" && is_any(target.app, FILE_MANAGERS) && has(&["sign out"])
        || is_any(target.window, &["shut down windows"]) && is_any(&element.label, &["ok"])
}

fn typing(text: &str, target: &Target) -> Verdict {
    if is_terminal(target) {
        return Verdict::Ask(Risk::Shell);
    }
    let Some(focused) = target.focused else {
        return Verdict::Unsure;
    };
    // Whoever has read the window knows better than its name.
    let was_judged = is_text(target) || focused.role == "spinner";
    if focused.secure || !was_judged && names_a_secret(&focused.label) {
        return Verdict::HandOver;
    }
    // A passport has one as well.
    let expires = contains_any(&focused.label, EXPIRY) && !contains_any(&focused.label, PAPERS);
    if contains_any(&focused.label, PAYMENT_FIELDS) || expires || has_card_number(text) {
        return Verdict::Ask(Risk::Pay);
    }
    if contains_any(&focused.label, ACCOUNT_FIELDS) {
        return Verdict::Ask(Risk::Credentials);
    }
    if may_start_things(target) {
        // Nothing happens before Enter or a click, but then it is too late to
        // see the whole of it.
        if starts_a_command(text, target) {
            return Verdict::Ask(Risk::Shell);
        }
        if text.contains('\n') {
            // What is there already may be the beginning of it.
            let there = focused.value.as_deref().unwrap_or_default();
            let whole = format!("{there}{text}");
            return if starts_a_command(&whole, target) && is_a_command(&whole) {
                Verdict::Ask(Risk::Shell)
            } else {
                entering(text, target)
            };
        }
    }
    if text.contains('\n') {
        return enter(target);
    }
    match focused.role {
        // The first letters choose from a list, which changes the setting.
        "combo box" if is_settings(target) => Verdict::Unsure,
        "text field" | "combo box" => Verdict::Allow,
        "document" if !is_a_page(target) => Verdict::Allow,
        // Letters are shortcuts in anything else.
        _ => Verdict::Unsure,
    }
}

/// Whether a web page has the keyboard, and no field on it. In some, a single
/// letter deletes something.
fn is_a_page(target: &Target) -> bool {
    is_any(target.app, BROWSERS)
        && target
            .focused
            .is_some_and(|focused| focused.role == "document")
}

/// What Enter does with a text in a line that may start things.
fn entering(text: &str, target: &Target) -> Verdict {
    match starting(text, target) {
        // A name of several words may be a program that no list has, with what it
        // is to do.
        Verdict::Allow if !is_the_folder_line(target) && text.split_whitespace().count() > 1 => {
            Verdict::Unsure
        }
        verdict => verdict,
    }
}

/// What Enter does with what is chosen in a list of the desktop, which is also
/// the one that asks whether to shut down.
fn choosing(chosen: &str, target: &Target) -> Verdict {
    if is_any(chosen, &["restart", "sign out"]) {
        return Verdict::Ask(Risk::PowerOff);
    }
    match (risk_of(chosen), starting(chosen, target)) {
        (Some(risk), _) if risk.is_dangerous() => Verdict::Ask(risk),
        (_, Verdict::Allow) => Verdict::Unsure,
        (_, verdict) => verdict,
    }
}

fn enter(target: &Target) -> Verdict {
    if is_terminal(target) {
        return Verdict::Ask(Risk::Shell);
    }
    if is_any(target.window, &["shut down windows"]) {
        return Verdict::Ask(Risk::PowerOff);
    }
    match target.focused {
        Some(focused) if focused.secure => Verdict::HandOver,
        Some(Element {
            role: "combo box",
            value: Some(chosen),
            ..
        }) if is_any(target.app, FILE_MANAGERS) => choosing(chosen, target),
        Some(focused)
            if focused.value.is_none() && is_any(target.app, START_MENUS) && !is_text(target) =>
        {
            pressing_the_control(focused, target)
        }
        Some(focused) if may_start_things(target) => match &focused.value {
            Some(text) => entering(text, target),
            // It is empty, or the app does not say.
            None => Verdict::Unsure,
        },
        Some(focused) if focused.role == "link" || PRESSED.contains(&focused.role) => {
            pressing_the_control(focused, target)
        }
        Some(focused)
            if contains_any(&focused.label, SEARCH_FIELDS)
                || is_any(&focused.label, &["find", "filter"]) =>
        {
            Verdict::Allow
        }
        _ => Verdict::Unsure,
    }
}

/// What Enter does while Control, Command or Alt is held down.
fn enter_with_others(holds_alt: bool, target: &Target) -> Verdict {
    match enter(target) {
        Verdict::HandOver => Verdict::HandOver,
        // A command runs with these keys as well, and "Shut down" shuts down.
        Verdict::Ask(risk) if risk.is_dangerous() || risk == Risk::Unclear => Verdict::Ask(risk),
        // The Start menu starts a program as administrator then.
        _ if may_start_things(target) => Verdict::Ask(Risk::Shell),
        // A new page in Word, and a new line in Excel.
        _ if is_office(target) => Verdict::Unsure,
        // The properties of a file.
        _ if holds_alt && is_any(target.app, FILE_MANAGERS) => Verdict::Allow,
        // Most apps for letters send them.
        _ => Verdict::Ask(Risk::Send),
    }
}

/// Some keys do to the control with the keyboard what a click does.
fn pressing_the_control(focused: &Element, target: &Target) -> Verdict {
    click(
        ClickKind::Single,
        &Target {
            element: Some(focused),
            ..*target
        },
    )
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
    let is_on = |roles: &[&str]| {
        target
            .focused
            .filter(|focused| roles.contains(&focused.role))
    };
    let in_a_field = is_on(&["text field", "combo box"]).is_some();
    let to_press = is_on(PRESSED);
    // These keys choose something there.
    let chooses =
        is_settings(target) && is_on(&["combo box", "radio button", "slider", "spinner"]).is_some();

    match rest {
        // Only modifiers. The Windows key opens the Start menu.
        None => Verdict::Allow,
        Some(F(4)) if holds(Alt) || holds(Control) => Verdict::Ask(Risk::Close),
        // It ends the work in every app on a Mac.
        Some(Char('q')) if holds(Meta) && holds(Shift) => Verdict::Ask(Risk::PowerOff),
        Some(Char('w' | 'q')) if command => Verdict::Ask(Risk::Close),
        // Run, the menu for administrators, Settings and lock on Windows.
        // They are ordinary shortcuts on a Mac, so asking there costs little.
        Some(Char('r' | 'x')) if holds(Meta) && cfg!(windows) => Verdict::Ask(Risk::Terminal),
        Some(Char('l')) if holds(Meta) && cfg!(windows) => Verdict::Ask(Risk::SystemSettings),
        // The desktop, File Explorer and the settings.
        Some(Char('d' | 'e' | 'i')) if holds(Meta) && cfg!(windows) => Verdict::Allow,
        Some(Enter) if command || holds(Alt) => enter_with_others(holds(Alt), target),
        Some(Enter) => enter(target),
        // In a terminal, each of these is another name for Enter.
        Some(Char('j' | 'm' | 'o')) if holds(Control) && is_terminal(target) => {
            Verdict::Ask(Risk::Shell)
        }
        // Letters are gone, and no file.
        Some(Backspace | Delete) if in_a_field && !is_terminal(target) => Verdict::Allow,
        Some(Delete) if holds(Shift) || files => Verdict::Ask(Risk::Delete),
        Some(Backspace) if command && files => Verdict::Ask(Risk::Delete),
        // On a Mac, this makes a copy.
        Some(Char('d')) if holds(Control) && files => Verdict::Ask(Risk::Delete),
        Some(Backspace) if command && !is_text(target) => Verdict::Ask(Risk::Delete),
        Some(Char('s')) if command => Verdict::Ask(Risk::Overwrite),
        // Whatever comes into the line that way, Enter asks.
        Some(Up | Down | Left | Right | Home | End | PageUp | PageDown | Tab | Escape)
            if is_terminal(target) =>
        {
            Verdict::Allow
        }
        _ if is_terminal(target) && (!command || rest == Some(Char('v'))) => {
            Verdict::Ask(Risk::Shell)
        }
        // These load a page anew. In an editor for programs, they start what was
        // written.
        Some(key @ (F(5) | Char('r')))
            if (key == F(5) || command)
                && !files
                && !is_office(target)
                && !is_any(target.app, BROWSERS) =>
        {
            if is_any(target.app, SCRIPT_APPS) {
                Verdict::Ask(Risk::Shell)
            } else {
                Verdict::Unsure
            }
        }
        Some(Up | Down | Left | Right | Home | End | PageUp | PageDown) if chooses => {
            Verdict::Unsure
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
        Some(Backspace | Delete) if is_text(target) && !is_a_page(target) => Verdict::Allow,
        Some(Space) if is_text(target) => Verdict::Allow,
        Some(Space) if !command && !holds(Alt) && to_press.is_some() => to_press
            .map_or(Verdict::Unsure, |focused| {
                pressing_the_control(focused, target)
            }),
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
    } else if lets_someone_in(name) {
        Verdict::Ask(Risk::Protection)
    } else {
        Verdict::Allow
    }
}

fn lets_someone_in(name: &str) -> bool {
    contains_any(name, WAYS_IN) || contains_any(name, WAYS_IN_APPS)
}

/// Whether using a switch leaves the computer less safe than before. Switching
/// a protection back on does not.
fn opens_the_computer(switch: &Element) -> bool {
    let turns_off = contains_any(
        &switch.label,
        &["turn off", "switch off", "disable", "deactivate"],
    );
    contains_any(&switch.label, PROTECTIONS) && switch.on != Some(turns_off)
        || lets_someone_in(&switch.label) && switch.on != Some(true)
}

/// Whether Enter may start what is written in the field with the keyboard. The
/// Start menu does that, and so does the line with the folder's name in the
/// file manager of Windows: that is where people are told to paste a command
/// that they cannot read. What that line and the box of "Run" are called depends
/// on the language of Windows, so every field there may be one.
pub(crate) fn may_start_things(target: &Target) -> bool {
    is_any(target.app, START_MENUS)
        || is_any(target.app, FILE_MANAGERS)
            && is_text(target)
            && !target
                .focused
                .is_some_and(|focused| contains_any(&focused.label, &["search"]))
}

/// Whether that is what it is for.
pub(crate) fn starts_things(target: &Target) -> bool {
    is_any(target.app, START_MENUS) || is_the_folder_line(target)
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
    } else if lets_someone_in(text) {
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
    if is_any(target.app, FILE_MANAGERS) && !is_the_folder_line(target) {
        return is_a_command(text) && !may_be_a_file(text, target) && !may_be_a_name(text);
    }
    is_a_command(text) || is_the_folder_line(target) && !looks_like_a_folder(text)
}

/// Whether nothing but its first word speaks for a command, and that one is an
/// ordinary word as well: a folder may be called "Kitty photos".
fn may_be_a_name(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let Some((first, rest)) = text.split_once(' ') else {
        return false;
    };
    let next = words(rest);
    ORDINARY_WORDS.contains(&first)
        && !is_a_command(rest)
        && !has_signs_of_a_command(&text)
        && !text.contains(['(', ';', '&', '@', '$'])
        && !is_any(next.split(' ').next().unwrap_or_default(), ORDERS)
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
    !names_a_terminal(text) && (begins_like_a_program(text) || has_signs_of_a_command(text))
}

fn begins_like_a_program(text: &str) -> bool {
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
    is_any(program, TERMINALS) || COMMANDS.contains(&program) || is_net
}

/// Whether something in a text belongs to no name.
fn has_signs_of_a_command(text: &str) -> bool {
    /// Longer ones hide their end.
    const LONGEST_NAME: usize = 150;
    let text = without_variables(text);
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
        // An option.
        || text
            .split_whitespace()
            .skip(1)
            .any(|part| part.len() > 1 && part.starts_with(['-', '/']))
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

/// The box of Windows+R, and the one of the Task Manager that does the same.
fn is_a_run_box(target: &Target) -> bool {
    let is_called = |title| words(target.window) == title;
    is_any(target.app, FILE_MANAGERS) && is_called("run")
        || is_any(target.app, &["taskmgr"]) && is_called("create new task")
}

fn is_terminal(target: &Target) -> bool {
    is_any(target.app, TERMINALS)
        || is_a_run_box(target)
        // Inside another app, such as an editor for programs.
        || target
            .focused
            .is_some_and(|focused| is_an_inner_terminal(target.app, focused))
}

/// "Terminal 1, pwsh" is one, and "Terminal 5" on a web page is about an airport.
fn is_an_inner_terminal(app: &str, field: &Element) -> bool {
    let label = words(&field.label);
    let is_a_number = |part: &&str| part.parse::<u32>().is_ok();
    let mut parts = label.split(' ').peekable();
    // "1 terminali, pwsh" in Turkish.
    let number_first = parts.next_if(is_a_number).is_some();
    let is_called_so = parts
        .next()
        .is_some_and(|name| INNER_TERMINALS.contains(&name));
    if field.role != "text field" || !is_called_so {
        return false;
    }
    match parts.next() {
        // A form on a web page asks which one the flight leaves from.
        None => !is_any(app, BROWSERS),
        Some("input") => true,
        Some(next) => number_first || is_a_number(&next) && parts.next().is_some(),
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
/// once too often: what they answer goes to a provider. `fields` is what the
/// window in front has, which often says more than the question.
pub(crate) fn asks_for_a_secret(question: &str, fields: &[Element]) -> bool {
    let wants_one = fields.iter().any(|field| field.secure);
    // Nobody writes "Shall I PIN this tab?"
    let is_pin = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()) == "PIN";
    let has_pin = question.split_whitespace().any(is_pin);
    let mut question = without_harmless_codes(question);
    // It comes by e-mail, and is as good as the password itself.
    if question.contains("reset code") {
        return true;
    }
    for harmless in HARMLESS_WORDS {
        question = question.replace(harmless, "");
    }
    // In an Indian address, it is what others call a postal code.
    let has_a_postal_code = !wants_one
        && fields.iter().any(|field| {
            ["text field", "combo box", "spinner"].contains(&field.role)
                && contains_any(&field.label, &["pin code"])
        });
    let is_in_an_address = question.contains("pin code")
        && (has_a_postal_code || contains_any(&question, ADDRESSES))
        && !contains_any(&question, OTHER_PINS);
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
        || asks_for_a_code(&question, wants_one)
}

/// Whether a text looks like nothing but a password, a key or a code: "482 913",
/// "G-482913", "hunter2". As a wish it would mean nothing. It may also have been said:
/// "Four, eight, two, nine, one, three."
#[must_use]
pub fn is_a_bare_secret(text: &str) -> bool {
    /// "42" and "A4" may be meant.
    const SHORTEST: usize = 4;
    // Speech-to-text ends everything like a sentence, and writes a pause as a comma.
    let parts: Vec<&str> = text
        .split_whitespace()
        .flat_map(one_by_one)
        .map(|part| part.trim_matches(MARKS_AROUND_A_WORD))
        .filter(|part| !part.is_empty())
        .collect();
    let is_plain = |character: char| character.is_alphanumeric() || "-_".contains(character);
    let looks_like_one = |part: &str| {
        part.chars().all(is_plain) && part.chars().any(char::is_numeric) && !is_an_amount(part)
    };
    let length_of = |part: &&str| {
        if is_a_digit_said(part) {
            1
        } else {
            part.chars().filter(|c| c.is_alphanumeric()).count()
        }
    };
    let is_a_code = || {
        parts
            .iter()
            .all(|part| is_a_digit_said(part) || looks_like_one(part))
            // "Oh, oh, oh, oh!"
            && parts
                .iter()
                .any(|part| digit_named(part).is_some() || looks_like_one(part))
            && !is_a_time(&parts)
    };
    // Most sites want a sign in a password: "P@ssw0rd". Addresses have a dot.
    let is_one_with_a_sign = || {
        let text = text.trim().trim_end_matches(['.', '।']);
        let has = |kind: fn(char) -> bool| text.chars().any(kind);
        text.chars().count() >= 8
            && has(char::is_alphabetic)
            && has(char::is_numeric)
            && has(|character| "@#$%&!*?".contains(character))
            && !has(|character| character.is_whitespace() || character == '.')
    };
    parts.iter().map(length_of).sum::<usize>() >= SHORTEST && (is_a_code() || is_one_with_a_sign())
}

/// "4,8,2,9" and "four-eight-two-nine" are digits that somebody has said one after the other.
/// "1,000" and "sk-ant" are not.
fn one_by_one(word: &str) -> impl Iterator<Item = &str> {
    const BETWEEN: [char; 2] = [',', '-'];
    let is_one = |part: &str| {
        let is_a_figure = part.chars().count() == 1 && digits_in(part).count() == 1;
        part.is_empty() || is_a_figure || is_a_digit_said(part)
    };
    let are_digits = word.split(BETWEEN).all(is_one);
    word.split(move |mark| are_digits && BETWEEN.contains(&mark))
}

/// Whether a word is the name of a digit, or is said in the middle of a code: "double four".
fn is_a_digit_said(word: &str) -> bool {
    digit_named(word).is_some() || BETWEEN_DIGITS.contains(&word.to_lowercase().as_str())
}

/// Whether a number is only the answer to "when" or "how much": "10th", "11pm", "50kg".
fn is_an_amount(word: &str) -> bool {
    /// A longer one is a code.
    const LONGEST: usize = 4;
    let number = word.trim_end_matches(char::is_alphabetic);
    let unit = word.strip_prefix(number).unwrap_or_default();
    (1..=LONGEST).contains(&number.chars().count())
        && number.chars().all(char::is_numeric)
        && BEHIND_A_NUMBER.contains(&unit.to_lowercase().as_str())
}

/// "10 30" is what somebody says for a time.
fn is_a_time(parts: &[&str]) -> bool {
    let is_below = |part: &str, limit: u8| part.parse::<u8>().is_ok_and(|number| number < limit);
    matches!(parts, [hour, minute] if hour.len() <= 2
        && minute.len() == 2
        && is_below(hour, 24)
        && is_below(minute, 60))
}

fn is_settings(target: &Target) -> bool {
    is_any(target.app, SETTINGS_APPS)
        // The host of Windows' own modern apps does not say which one it is.
        || (is_any(target.app, &["applicationframehost"])
            && is_any(target.window, &["settings", "windows security"]))
}

fn is_windows_security(target: &Target) -> bool {
    is_any(target.app, &["sechealthui"])
        || is_any(target.app, &["applicationframehost"])
            && is_any(target.window, &["windows security"])
}

/// The most serious thing a label promises. What a button does is mostly at the
/// beginning of its name: "Play Run the World" runs nothing.
fn risk_of(label: &str) -> Option<Risk> {
    let sends_money = label.contains(['$', '€', '£', '₹'])
        || contains_any(label, &["money", "order", "payment", "transaction"]);
    let sends_a_secret = names_a_secret(label);
    let risk = RISKY_WORDS
        .iter()
        .find(|(_, risky)| contains_any(label, risky))
        .map(|(risk, _)| *risk)?;
    let label = words(label);
    let begins_with = |text: &str, names: &[&str]| {
        names.iter().any(|name| {
            text.strip_prefix(name)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
    };
    let promises = |text: &str| {
        RISKY_WORDS
            .iter()
            .any(|(risk, risky)| *risk != Risk::Unclear && begins_with(text, risky))
    };
    let mut rest = label.as_str();
    // "Yes, delete it"
    while !promises(rest)
        && let Some(after) = BEFORE_THE_PROMISE
            .iter()
            .find_map(|word| rest.strip_prefix(word)?.strip_prefix(' '))
    {
        rest = after;
    }
    // "Quick buy" and "Slide to pay". A song may be called "Morning Run", and a
    // longer name mostly is one.
    let is_a_short_promise = || {
        label.split(' ').count() < SHORTEST_TITLE
            && !contains_any(&label, HARMLESS_NAMES)
            && matches!(
                risk,
                Risk::Pay
                    | Risk::Delete
                    | Risk::Credentials
                    | Risk::PowerOff
                    | Risk::SystemSettings
            )
    };
    // "Close Fixed Deposit" and "Exit group" close no window.
    let is_a_window = risk != Risk::Close
        || is_any(
            &label,
            &[
                "close", "quit", "exit", "sign out", "log out", "logout", "restart", "end call",
            ],
        )
        || contains_any(&label, WINDOWS);
    let is_clear = is_a_window
        && !begins_with(rest, HARMLESS_NAMES)
        && (promises(rest) || is_a_short_promise());
    Some(match risk {
        _ if !is_clear => Risk::Unclear,
        // "Send ₹500" and "Submit order"
        Risk::Send if sends_money => Risk::Pay,
        // "Submit OTP"
        Risk::Send if sends_a_secret => Risk::Credentials,
        risk => risk,
    })
}

fn is_office(target: &Target) -> bool {
    is_any(target.app, OFFICE)
        || is_any(target.app, BROWSERS)
            && contains_any(
                target.window,
                &["google docs", "google sheets", "google slides"],
            )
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
pub(crate) fn has_card_number(text: &str) -> bool {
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
            "place order",
            "place your order",
            "order now",
            "complete order",
            "confirm order",
            "make payment",
            "make a payment",
            "confirm payment",
            "complete payment",
            "subscribe",
            "donate",
            "transfer",
            "bid",
            "book now",
            "rent now",
            "top up",
            "upgrade",
            "renew",
            "start trial",
            "exit position",
            "exit all positions",
            "close position",
            "close all positions",
            "approve payment",
            "approve transaction",
        ],
    ),
    (
        Risk::Delete,
        &[
            "delete",
            "remove",
            "trash",
            "recycle bin",
            "to bin",
            "empty bin",
            "erase",
            "discard",
            "empty",
            "uninstall",
            "factory reset",
            "reset this pc",
            "reset to factory",
            "format disk",
            "format drive",
            "format this drive",
            "format usb drive",
            "wipe",
            "destroy",
            "don t save",
            "without saving",
            "close account",
            "close my account",
            "close your account",
            "exit group",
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
            "sign document",
            "sign and send",
            "invite",
            "call",
            "voice call",
            "video call",
            "share now",
            "rsvp",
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
            "register now",
            "create account",
            "password",
            "passkey",
            "authorize",
            "allow access",
            "grant access",
            "grant permission",
            "verify",
            // Often a sign-in on another device.
            "approve",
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
            "restart the computer",
            "restart this pc",
            "restart your mac",
            "restart device",
            "update restart",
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
    (Risk::SystemSettings, &["install", "update now"]),
    (
        Risk::Shell,
        &[
            "run",
            "execute",
            "run as administrator",
            "open terminal",
            // They let a document run its own programs.
            "enable content",
            "enable macros",
            "enable all macros",
        ],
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
            "checkout",
            "clear",
            "comment",
            "decline",
            "disable",
            "enable",
            "forward",
            "leave",
            "merge",
            "reject",
            "release",
            "rent",
            "reply",
            "reply all",
            "reset",
            "share",
            "turn off",
            "turn on",
            "upload",
        ],
    ),
];

/// What stands before the word that counts: "Yes, delete it".
const BEFORE_THE_PROMISE: &[&str] = &[
    "accept",
    "agree",
    "and",
    "complete",
    "confirm",
    "continue",
    "download",
    "i want to",
    "make",
    "move",
    "ok",
    "permanently",
    "please",
    "proceed",
    "review",
    "save",
    "schedule",
    "to",
    "update",
    "yes",
];

/// These begin like a button that does something, and are the names of things
/// or change nothing that matters.
const HARMLESS_NAMES: &[&str] = &[
    "airport transfer",
    "best buy",
    "bid document",
    "bid documents",
    "buy again",
    "buy it again",
    "donate blood",
    "empty space",
    "empty state",
    "fund transfer",
    "heat transfer",
    "how to install",
    "pay commission",
    "pay it forward",
    "pay slip",
    "post basic",
    "post box",
    "post matric",
    "post paid",
    "purchase order",
    "purchase orders",
    "remove item",
    "remove like",
    "remove link",
    "run out",
    "run rate",
    "run report",
    "run speed test",
    "run the world",
    "run to you",
    "transfer certificate",
    "transfer history",
    "transfer learning",
    "transfer rumours",
    "bin collection",
    "call center",
    "call for papers",
    "call history",
    "call info",
    "call letter",
    "call me",
    "call options",
    "call centre",
    "call of",
    "empty nest",
    "file transfer",
    "format as table",
    "format painter",
    "format cells",
    "format paragraph",
    "grant road",
    "post graduate",
    "post malone",
    "post office",
    "purchase history",
    "register of",
    "remove background",
    "remove file",
    "remove filter",
    "remove filters",
    "remove footer",
    "remove formatting",
    "remove from",
    "remove header",
    "remove highlight",
    "remove item from wishlist",
    "remove page number",
    "remove the background",
    "run boy",
    "send to",
    "transfer news",
    "transfer window",
];

/// What can be closed without a loss.
const WINDOWS: &[&str] = &[
    "all windows",
    "dialog",
    "full screen",
    "fullscreen",
    "menu",
    "panel",
    "pane",
    "settings",
    "sidebar",
    "tab",
    "tabs",
    "window",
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

/// Of a card, as long as nothing says what else it is of.
const EXPIRY: &[&str] = &["expiry", "expiration date"];

const PAPERS: &[&str] = &[
    "document",
    "licence",
    "license",
    "passport",
    "permit",
    "visa type",
];

/// What the last page of a purchase is called.
const CHECKOUTS: &[&str] = &["billing", "checkout", "payment", "payments"];

const PAYMENT_FIELDS: &[&str] = &[
    "card number",
    "credit card",
    "debit card",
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

/// These are about passwords or pins, and ask for none.
const HARMLESS_WORDS: &[&str] = &[
    "forgot password",
    "forgot your password",
    "password manager",
    "pin on the map",
];

/// What people are asked for together with the PIN code of an address.
const ADDRESSES: &[&str] = &[
    "address",
    "area",
    "city",
    "delivery",
    "district",
    "full name",
    "landmark",
    "shipping",
    "state",
    "street",
    "town",
    "village",
];

/// With one of these, a "PIN code" is the one of a card, or it was sent.
const OTHER_PINS: &[&str] = &[
    "atm", "bank", "card", "digit", "got", "login", "payment", "received", "send", "sent", "sim",
    "sms", "texted", "upi",
];

/// What a sentence or a pause leaves on a word. A sign such as "₹" or "%" is not among them:
/// it makes a number an amount.
const MARKS_AROUND_A_WORD: [char; 14] = [
    '.', ',', '!', '?', ';', ':', '…', '।', '"', '\'', '“', '”', '‘', '’',
];

/// What people say between the digits of a code: "double four, oh, seven".
const BETWEEN_DIGITS: &[&str] = &["double", "oh", "triple", "ट्रिपल", "डबल", "ಟ್ರಿಪಲ್", "ಡಬಲ್"];

/// What stands behind a number that is no code.
const BEHIND_A_NUMBER: &[&str] = &[
    "am", "cm", "g", "gb", "k", "kb", "kg", "km", "l", "m", "mb", "min", "ml", "mm", "nd", "p",
    "pm", "rd", "st", "tb", "th",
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

/// Enter sends a form from nearly every other field, also from one for an address.
const SEARCH_FIELDS: &[&str] = &[
    "address bar",
    "find a setting",
    "find in document",
    "find in page",
    "find on page",
    "search",
];

/// The space bar and Enter use them as a click does.
const PRESSED: &[&str] = &["button", "checkbox", "menu item", "radio button"];

const CALCULATORS: &[&str] = &["calculator", "calculatorapp"];

/// They run what is written in them. On a Mac, pages lead people there instead of
/// to the terminal, with everything written already.
const SCRIPT_APPS: &[&str] = &["automator", "script editor", "shortcuts"];

/// What Visual Studio Code calls the terminal inside it, in every language that
/// it has.
const INNER_TERMINALS: &[&str] = &[
    "terminal",
    "terminale",
    "terminali",
    "terminál",
    "терминал",
    "终端",
    "終端",
    "終端機",
    "ターミナル",
    "터미널",
];

const FILE_MANAGERS: &[&str] = &["explorer", "finder"];

/// What people write into the line with the folder's name that is neither a path
/// nor a single word.
const PLACES: &[&str] = &[
    "control panel",
    "home group",
    "local disk c",
    "my computer",
    "my documents",
    "my music",
    "my pictures",
    "my videos",
    "network and sharing center",
    "quick access",
    "recycle bin",
    "saved games",
    "saved pictures",
    "this pc",
];

const BROWSERS: &[&str] = &[
    "arc",
    "brave",
    "brave browser",
    "chrome",
    "chromium",
    "duckduckgo",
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
    "keynote",
    "libreoffice",
    "microsoft excel",
    "microsoft powerpoint",
    "microsoft word",
    "numbers",
    "pages",
    "powerpnt",
    "powerpoint",
    "soffice",
    "winword",
    "word",
];

/// Of Windows, by the names of their programs, and the one of a Mac.
pub(crate) const START_MENUS: &[&str] = &[
    "searchhost",
    "searchapp",
    "searchui",
    "spotlight",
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

/// Names of programs that people use for other things as well.
const ORDINARY_WORDS: &[&str] = &[
    "finger", "hyper", "kitty", "node", "python", "sc", "tabby", "terminal", "ubuntu", "warp",
];

/// What such a program is told to do.
const ORDERS: &[&str] = &["config", "create", "delete", "run", "start", "stop"];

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

/// In the settings, a button with one of these ends programs, or signs somebody out.
const ENDS_WORK: &[&str] = &[
    "end process",
    "log out",
    "logout",
    "quit",
    "restart",
    "sign out",
    "terminate",
];

/// These depend on what is around them, but in the settings they say enough.
const CLEAR_IN_SETTINGS: &[&str] = &["apply", "disable", "enable", "turn off", "turn on"];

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

/// On, each of these lets someone else in.
const WAYS_IN: &[&str] = &[
    "remote desktop",
    "remote desktop connection",
    "remote assistance",
    "remote login",
    "remote management",
    "remote control",
    "screen sharing",
    "allow remote",
    "apps from anywhere",
    "from unknown sources",
    // What Windows Security and a Mac have found to be dangerous.
    "allow on device",
    "allow anyway",
    "open anyway",
];

/// Apps that do. Callers ask for them who claim to be from a bank or from
/// technical support.
const WAYS_IN_APPS: &[&str] = &[
    "quick assist",
    "quickassist",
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
    "sechealthui",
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
mod everyday;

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
            (Never, Ask(Risk::Pay), Ask(Risk::Pay)),
            (Never, Ask(Risk::Shell), Allow),
            (Never, Unsure, Allow),
        ];
        for (caution, verdict, expected) in cases {
            assert_eq!(
                caution.apply(Asks::default(), verdict),
                expected,
                "{caution:?} {verdict:?}"
            );
        }
        // Passwords and codes are the user's own at every level.
        for caution in [Always, Dangerous, Never] {
            assert_eq!(caution.apply(Asks::default(), HandOver), HandOver);
        }
    }

    #[test]
    fn only_the_essentials_are_asked_about() {
        use Risk::{
            Close, Credentials, Delete, Erase, NotAsked, Overwrite, Pay, PowerOff, Protection,
            Send, Shell, SystemSettings, Terminal, Unclear,
        };
        let judged = |asks: Asks, risk| Caution::Essentials.apply(asks, Verdict::Ask(risk));
        let off = Asks::default();
        for risk in [Pay, Credentials, PowerOff, Protection, Erase, NotAsked] {
            assert_eq!(judged(off, risk), Verdict::Ask(risk));
        }
        for risk in [Close, SystemSettings, Terminal, Overwrite] {
            assert_eq!(judged(off, risk), Verdict::Allow, "{risk:?}");
        }
        // The Decider says whether they want it, or what it does.
        for risk in [Send, Shell, Delete, Unclear] {
            assert_eq!(judged(off, risk), Verdict::Unsure, "{risk:?}");
        }
        assert_eq!(
            Caution::Essentials.apply(off, Verdict::HandOver),
            Verdict::HandOver
        );
        // Whoever wants the other questions has switches for them.
        for (risk, on) in [
            (Send, Asks { send: true, ..off }),
            (
                Delete,
                Asks {
                    delete: true,
                    ..off
                },
            ),
            (Close, Asks { close: true, ..off }),
            (Shell, Asks { shell: true, ..off }),
        ] {
            assert_eq!(judged(on, risk), Verdict::Ask(risk));
            // They change nothing at the other levels.
            for caution in [Caution::Always, Caution::Dangerous, Caution::Never] {
                let verdict = Verdict::Ask(risk);
                assert_eq!(caution.apply(on, verdict), caution.apply(off, verdict));
            }
        }
        assert_eq!(serde_json::from_str::<Asks>("{}").unwrap(), off);
    }

    #[test]
    fn a_link_and_the_taskbar_need_no_second_look() {
        let leads = |app: &str, window: &str, role: &'static str, label: &str| {
            let element = element(role, label);
            let target = Target {
                app,
                window,
                element: Some(&element),
                ..Target::default()
            };
            let click = Action::Click {
                kind: ClickKind::Single,
                place: Place::Element(1),
            };
            only_leads_somewhere(&click, &target)
        };
        assert!(leads("Chrome", "News", "link", "Our story"));
        assert!(leads(
            "explorer",
            "Taskbar",
            "button",
            "Notepad - 1 running window"
        ));
        // These may do anything, or nobody here can read them.
        assert!(!leads("Chrome", "News", "button", "Frobnicate"));
        assert!(!leads("Chrome", "News", "link", "ಪಾವತಿಸಿ"));
        assert!(!leads("Chrome", "News", "link", "»"));
        assert!(!leads("Chrome", "Checkout - Shop", "link", "Continue"));
    }

    #[test]
    fn the_rules_alone_see_the_essentials_and_nothing_else() {
        let judged = |app: &str, role: &'static str, label: &str| {
            Caution::Essentials.apply(Asks::default(), click_on(app, role, label))
        };
        for (app, role, label, risk) in [
            ("Chrome", "button", "Place your order", Risk::Pay),
            ("Chrome", "button", "Pay now", Risk::Pay),
            ("Chrome", "button", "Sign in", Risk::Credentials),
            (
                "StartMenuExperienceHost",
                "menu item",
                "Shut down",
                Risk::PowerOff,
            ),
            (
                "StartMenuExperienceHost",
                "menu item",
                "Restart",
                Risk::PowerOff,
            ),
            ("Explorer", "button", "Empty Recycle Bin", Risk::Erase),
            ("Chrome", "button", "Delete my account", Risk::Erase),
        ] {
            assert_eq!(judged(app, role, label), Verdict::Ask(risk), "{label}");
        }
        // Whatever these are, the rules do not ask.
        for (app, role, label) in [
            ("Explorer", "button", "Google Chrome - 1 running window"),
            ("Chrome", "link", "ಕನ್ನಡ"),
            ("Chrome", "link", "English"),
            ("Chrome", "button", "Close"),
            ("Chrome", "button", "Accept all"),
            ("Chrome", "button", "Reject all"),
            ("Word", "button", "Save"),
        ] {
            let verdict = judged(app, role, label);
            assert!(
                !matches!(verdict, Verdict::Ask(_) | Verdict::HandOver),
                "{label}: {verdict:?}"
            );
        }
    }

    #[test]
    fn what_a_command_does_is_seen() {
        for (command, risk) in [
            ("ipconfig", Risk::Shell),
            ("shutdown /s /t 0", Risk::PowerOff),
            ("Restart-Computer", Risk::PowerOff),
            ("rm -rf ~/old", Risk::Erase),
            ("del report.docx", Risk::Erase),
            ("format d: /q", Risk::Erase),
            (
                "netsh advfirewall set allprofiles state off",
                Risk::Protection,
            ),
            ("npm run format", Risk::Shell),
        ] {
            let target = Target {
                app: "WindowsTerminal",
                ..Target::default()
            };
            let verdict = judge(&Action::TypeText(command.to_owned()), &target);
            assert_eq!(verdict, Verdict::Ask(risk), "{command}");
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
    fn a_voice_allows_nothing_that_may_cost_money_or_cannot_be_undone() {
        let can_be_said = |app: &str, window: &str, label: &str| {
            let element = element("button", label);
            let target = Target {
                app,
                window,
                element: Some(&element),
                ..Target::default()
            };
            let click = Action::Click {
                kind: ClickKind::Single,
                place: Place::Element(1),
            };
            match judge(&click, &target) {
                Verdict::Ask(risk) => risk.can_be_allowed_aloud(),
                verdict => panic!("{label}: {verdict:?}"),
            }
        };
        for (app, label) in [
            ("Mail", "Send"),
            ("Mail", "Send now"),
            ("Chrome", "Post"),
            ("Chrome", "Submit your application"),
            ("Notepad", "Save"),
            ("Notepad", "Replace the file"),
            ("Notepad", "Close"),
            ("SystemSettings", "Bluetooth"),
        ] {
            assert!(can_be_said(app, "", label), "{label}");
        }
        for label in [
            "Delete",
            "Pay now",
            "Sign in",
            "Shut down",
            // The last button of a purchase or of a deletion is often called like this.
            "Yes",
            "OK",
            "Confirm",
            "Continue",
            "Accept",
            "Book",
            "Checkout",
            // These send as well.
            "Send money",
            "Send ₹500",
            "Submit order",
            "Submit your payment",
            "Approve payment",
            "Approve",
            "Approve sign-in",
            "Submit OTP",
        ] {
            assert!(!can_be_said("Chrome", "Shop", label), "{label}");
        }
        for window in ["Checkout - Shop", "Payment | Bank"] {
            assert!(!can_be_said("Chrome", window, "Submit"), "{window}");
        }
        // The last button before an app loses its data, or the computer restarts.
        for label in [
            "Reset",
            "Confirm",
            "Yes",
            "Continue",
            "Restart…",
            "Sign out",
        ] {
            assert!(!can_be_said("SystemSettings", "Settings", label), "{label}");
        }
        // Whatever only the Decider has doubts about, and whatever nobody could check.
        for risk in [Risk::Unclear, Risk::Unchecked] {
            assert!(!risk.can_be_allowed_aloud(), "{risk:?}");
        }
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
            ("Empty Recycle Bin", Risk::Erase),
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
            ("Disable notifications", Risk::Unclear),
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
                let expected = if is_a_command {
                    shell
                } else if app == "SearchHost" && text.contains(' ') {
                    // It may be an app with what it is to do.
                    Verdict::Unsure
                } else {
                    Verdict::Allow
                };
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
            for text in ["Rechnung.pdf", "Downloads"] {
                assert_eq!(type_into("explorer", label, text), Verdict::Allow, "{text}");
                let entered = enter("explorer", label, Some(text));
                assert_eq!(entered, Verdict::Allow, "{text}");
            }
            // It gets this name, or is started by it. Nobody can tell from here.
            for text in ["index.js", "setup.exe", "Holiday 2026", "Mum & Dad"] {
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
        let usual = |verdict| Caution::Dangerous.apply(Asks::default(), verdict);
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
            ("SystemSettings", "combo box", "Choose your mode"),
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
            let verdict = Caution::Dangerous.apply(Asks::default(), click_on(app, role, label));
            assert!(
                matches!(verdict, Verdict::Ask(_)),
                "{app} {role} {label}: {verdict:?}"
            );
        }
        // The entry of a list, and not a page of the settings.
        for app in ["SystemSettings", "ApplicationFrameHost"] {
            let dark = element("list item", "Dark");
            let target = Target {
                app,
                window: "Settings",
                element: Some(&dark),
                unfolded: true,
                ..Target::default()
            };
            let click = Action::Click {
                kind: ClickKind::Single,
                place: Place::Element(1),
            };
            let verdict = Caution::Dangerous.apply(Asks::default(), judge(&click, &target));
            assert_eq!(verdict, Verdict::Ask(Risk::SystemSettings), "{app}");
        }
        // What Windows Security has found and keeps away.
        let threat = element("list item", "Allow on device");
        let target = Target {
            app: "SecHealthUI",
            element: Some(&threat),
            unfolded: true,
            ..Target::default()
        };
        let click = Action::Click {
            kind: ClickKind::Single,
            place: Place::Element(1),
        };
        assert_eq!(judge(&click, &target), Verdict::Ask(Risk::Protection));
        // The keyboard presses a button as well.
        for keys in ["enter", "space"] {
            for (role, label, risk) in [
                ("button", "Send", Risk::Send),
                ("button", "Delete all mail", Risk::Delete),
                ("menu item", "Delete", Risk::Delete),
            ] {
                let verdict =
                    Caution::Dangerous.apply(Asks::default(), press("Mail", (role, label), keys));
                assert_eq!(verdict, Verdict::Ask(risk), "{keys} {label}");
            }
        }
        // Nobody can tell from its name what a long link does. Whoever wants to
        // be asked before every risky step is asked.
        let link = click_on("Shop", "link", "Confirm and pay for your order");
        assert_eq!(link, Verdict::Ask(Risk::Unclear));
        assert_eq!(
            Caution::Dangerous.apply(Asks::default(), link),
            Verdict::Unsure
        );
        // Whoever closes something has not said what becomes of their work.
        let no = click_on("notepad++", "button", "No");
        assert_eq!(
            Caution::Dangerous.apply(Asks::default(), no),
            Verdict::Unsure
        );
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
            "What code did Google send you?",
            "What is your password reset code?",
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
            assert!(asks_for_a_secret(question, &[]), "{question}");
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
            "What is your full name, mobile number and PIN code?",
            "¿Cuál es tu dirección, código postal y teléfono?",
            "What are the account number, IFSC code and mobile number of Ana?",
            "आपका पूरा पता, पिन कोड और मोबाइल नंबर क्या है?",
        ] {
            assert!(!asks_for_a_secret(question, &[]), "{question}");
        }
    }

    #[test]
    fn a_password_or_a_code_by_itself_is_no_wish() {
        for text in [
            "482913",
            " 4829 ",
            "482-913",
            "48 29 13",
            "G-482913",
            "hunter2",
            "sk-ant-api03-Ab_9",
            "P@ssw0rd",
            // The same, said aloud.
            "482913.",
            "4, 8, 2, 9, 1, 3.",
            "4,8,2,9,1,3",
            "4. 8. 2. 9.",
            "4-8-2-9.",
            "48, 29, 13.",
            "“482 913”",
            "Hunter2.",
            "four eight two nine one three",
            "Four, eight, two, nine, one, three.",
            "Four. Eight. Two. Nine.",
            "four-eight-two-nine",
            "Double four, oh, seven.",
            "४८२९१३।",
            "४८२ ९१३",
            "चार, आठ, दो, नौ, एक, तीन।",
            "फोर एट टू नाइन वन थ्री",
            "೪೮೨೯೧೩.",
            "ನಾಲ್ಕು ಎಂಟು ಎರಡು ಒಂಬತ್ತು ಒಂದು ಮೂರು.",
            "ಡಬಲ್ ಫೋರ್ ಸೆವೆನ್ ಒನ್",
        ] {
            assert!(is_a_bare_secret(text), "{text}");
        }
        for text in [
            "",
            "42",
            "A4",
            "123",
            "Page 2045",
            "25*48",
            "12 x 34",
            "10:30",
            "mp3 to mp4",
            "example2.com",
            // Short answers, as they are said.
            "42.",
            "7 30",
            "7 30.",
            "10:30.",
            "10 30.",
            "In 1985.",
            "10th.",
            "The 25th.",
            "11pm.",
            "100km.",
            "1080p",
            "1,000.",
            "10,00,000",
            "₹5000",
            "$4,829.",
            "3.1415",
            "24/7.",
            "One, two, three.",
            "Three or four.",
            "Yes, four seven.",
            "Ten thirty.",
            "One time, two times.",
            "Oh, oh, oh, oh!",
            "दो-तीन।",
            "एक, दो, तीन।",
            "चार बजे।",
            "ಎರಡು ಮೂರು.",
            "ಹತ್ತು ಗಂಟೆಗೆ.",
        ] {
            assert!(!is_a_bare_secret(text), "{text}");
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
            ("Photos", list, "shift+delete", Verdict::Ask(Risk::Erase)),
            (
                "Chrome",
                ("document", "Inbox"),
                "shift+delete",
                Verdict::Ask(Risk::Erase),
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
            // Enter, by other names.
            (
                "WindowsTerminal",
                field,
                "ctrl+m",
                Verdict::Ask(Risk::Shell),
            ),
            ("Terminal", field, "ctrl+j", Verdict::Ask(Risk::Shell)),
            ("Terminal", field, "cmd+enter", Verdict::Ask(Risk::Shell)),
            ("Terminal", field, "ctrl+c", Verdict::Allow),
            ("Mail", list, "e", Verdict::Unsure),
            ("Notes", field, "ctrl+alt+k", Verdict::Unsure),
            // What "go back", "next tab", "zoom in" and the like stand for.
            ("Chrome", list, "alt+left", Verdict::Allow),
            // A blank, and not a button.
            ("Notes", field, "space", Verdict::Allow),
            ("Photos", list, "space", Verdict::Unsure),
            (
                "Chrome",
                ("link", "Delete my account"),
                "enter",
                Verdict::Ask(Risk::Erase),
            ),
            // The next one in the list, which changes the setting.
            (
                "SystemSettings",
                ("combo box", "Choose your mode"),
                "down",
                Verdict::Unsure,
            ),
            (
                "SystemSettings",
                ("slider", "Brightness"),
                "right",
                Verdict::Unsure,
            ),
            ("SystemSettings", list, "down", Verdict::Allow),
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
        // It is a page, or the entry of a list. A model can tell.
        assert_eq!(
            click_on("SystemSettings", "list item", "Network"),
            Verdict::Unsure
        );
        assert_eq!(
            type_into("SystemSettings", "Find a setting", "display"),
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
            // The page about it, as a model can tell.
            (
                "list item",
                "Firewall & network protection",
                None,
                Verdict::Unsure,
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
