use std::{collections::HashMap, hash::Hash, mem};

use serde::Serialize;

use crate::{Rect, WindowId, secrets::is_secret_field};

/// Longer labels and values are cut, so one large text box cannot use up the
/// whole budget.
const LONGEST_TEXT: usize = 200;

/// One control in a window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Element {
    /// Stays the same for as long as the control exists. Never used again.
    pub id: u32,
    pub role: &'static str,
    pub label: String,
    pub value: Option<String>,
    pub bounds: Rect,
    pub enabled: bool,
    pub focused: bool,
    /// Ticked, chosen or unfolded. `None` for something that never is.
    pub on: Option<bool>,
    /// For a password or a code. `value` is always `None`.
    pub secure: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowContents {
    pub window: WindowId,
    pub app: String,
    pub title: String,
    /// In reading order.
    pub elements: Vec<Element>,
    /// Some elements were left out to stay within the budget.
    pub truncated: bool,
    /// Where fields for passwords and codes are, also those that were left
    /// out. No model gets to see them.
    pub secrets: Vec<Rect>,
}

impl WindowContents {
    /// For a window whose contents are nobody's business.
    #[must_use]
    pub fn withheld(window: WindowId, app: String) -> Self {
        Self {
            window,
            app,
            title: "(hidden)".to_owned(),
            elements: Vec::new(),
            truncated: false,
            secrets: Vec::new(),
        }
    }
}

/// A control as an operating system reports it. `key` is the system's own
/// identity for it.
#[derive(Debug, Clone)]
pub struct Found<K> {
    pub key: K,
    pub role: &'static str,
    /// The user can click it, type in it or choose it.
    pub interactive: bool,
    pub label: String,
    pub value: Option<String>,
    pub bounds: Rect,
    pub enabled: bool,
    pub focused: bool,
    pub on: Option<bool>,
    pub secure: bool,
}

/// The places of all the fields for passwords and codes.
pub fn secret_areas<K>(found: &[Found<K>]) -> Vec<Rect> {
    found
        .iter()
        .filter(|found| found.is_secret())
        .map(|found| found.bounds)
        .collect()
}

impl<K> Found<K> {
    /// Whether the system knows it as a field for a password, or its name says
    /// that it is one for a password or a code.
    fn is_secret(&self) -> bool {
        self.secure || is_secret_field(self.role, &self.label)
    }

    /// Shortens long texts, and drops the value of a secret field.
    pub fn into_element(self, id: u32) -> (K, Element) {
        let secure = self.is_secret();
        let label = shorten(&self.label);
        let value = self
            .value
            .filter(|_| !secure)
            .map(|value| shorten(&value))
            .filter(|value| !value.is_empty() && *value != label);
        let element = Element {
            id,
            role: self.role,
            label,
            value,
            bounds: self.bounds,
            enabled: self.enabled,
            focused: self.focused,
            on: self.on,
            secure,
        };
        (self.key, element)
    }
}

/// How many controls around the one at a point are worth looking at. A button
/// may be built of a few layers.
const MOST_AROUND: usize = 5;

/// Which of the controls at one point a click is about. They come from the
/// innermost outwards: what lies on a button is often a text or a picture of
/// its own. A page is around everything that is on it, so it says nothing
/// about what was clicked.
pub fn meant_by_a_click<K>(at_point: impl IntoIterator<Item = Found<K>>) -> Option<Found<K>> {
    let mut around = at_point.into_iter().take(1 + MOST_AROUND);
    let innermost = around.next()?;
    if innermost.interactive {
        return Some(innermost);
    }
    around
        .take_while(|found| found.role != "document")
        .find(|found| found.interactive)
        .or(Some(innermost))
}

/// Gives controls short, stable numbers.
#[derive(Debug)]
pub struct ElementIds<K> {
    known: HashMap<K, u32>,
    /// These stay known, whatever the next snapshot has.
    kept: Vec<u32>,
    last: u32,
}

impl<K> Default for ElementIds<K> {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
            kept: Vec::new(),
            last: 0,
        }
    }
}

impl<K: Eq + Hash> ElementIds<K> {
    /// The control with this number, if the latest snapshot had it, it was
    /// added since, or it is kept.
    #[must_use]
    pub fn key(&self, id: u32) -> Option<&K> {
        self.known
            .iter()
            .find_map(|(key, known)| (*known == id).then_some(key))
    }

    /// Keeps what is useful to a model, up to about `token_budget` tokens.
    /// Returns whether anything useful was left out.
    pub fn snapshot(
        &mut self,
        found: impl IntoIterator<Item = Found<K>>,
        token_budget: usize,
    ) -> (Vec<Element>, bool) {
        let mut seen = HashMap::new();
        let mut elements = Vec::new();
        let mut tokens = 0;
        let mut truncated = false;

        for item in found {
            let Some((key, mut element)) = useful(item) else {
                continue;
            };
            if seen.contains_key(&key) {
                continue;
            }

            // Roughly four characters to a token, plus the role, number and
            // position.
            tokens +=
                16 + (element.label.len() + element.value.as_ref().map_or(0, String::len)) / 4;
            if tokens > token_budget {
                truncated = true;
                break;
            }

            element.id = self.number(&key);
            seen.insert(key, element.id);
            elements.push(element);
        }

        for (key, id) in mem::take(&mut self.known) {
            if self.kept.contains(&id) {
                seen.entry(key).or_insert(id);
            }
        }
        self.known = seen;
        (elements, truncated)
    }

    /// Controls that are pointed out on the screen can still be asked about
    /// after a look at another window. Replaces what was said before.
    pub fn keep(&mut self, ids: &[u32]) {
        ids.clone_into(&mut self.kept);
    }

    /// Takes in a control that was looked at by itself. Those of the latest
    /// snapshot can still be used. Empty if there is nothing to say about it.
    pub fn add(&mut self, found: Option<Found<K>>) -> Vec<Element> {
        let Some((key, mut element)) = found.and_then(useful) else {
            return Vec::new();
        };
        element.id = self.number(&key);
        self.known.insert(key, element.id);
        vec![element]
    }

    fn number(&mut self, key: &K) -> u32 {
        self.known.get(key).copied().unwrap_or_else(|| {
            self.last += 1;
            self.last
        })
    }
}

/// The control, still without its number. `None` if it cannot be seen, or can
/// neither be used nor read.
fn useful<K>(item: Found<K>) -> Option<(K, Element)> {
    let visible = item.bounds.width >= 1.0 && item.bounds.height >= 1.0;
    let interactive = item.interactive;
    let (key, element) = item.into_element(0);
    let has_text = !element.label.is_empty() || element.value.is_some();
    (visible && (interactive || has_text)).then_some((key, element))
}

fn shorten(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(LONGEST_TEXT) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(key: u32, role: &'static str, label: &str) -> Found<u32> {
        Found {
            key,
            role,
            interactive: role == "button",
            label: label.into(),
            value: None,
            bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
            enabled: true,
            focused: false,
            on: None,
            secure: false,
        }
    }

    fn ids(elements: &[Element]) -> Vec<u32> {
        elements.iter().map(|element| element.id).collect()
    }

    #[test]
    fn ids_are_stable_and_never_reused() {
        let mut names = ElementIds::default();
        let (first, _) = names.snapshot([found(7, "button", "A"), found(8, "button", "B")], 999);
        let (second, _) = names.snapshot([found(8, "button", "B"), found(9, "button", "C")], 999);
        let (third, _) = names.snapshot([found(7, "button", "A")], 999);
        assert_eq!(ids(&first), [1, 2]);
        assert_eq!(ids(&second), [2, 3]);
        assert_eq!(ids(&third), [4]);
        // Only what was in the latest snapshot can be used.
        assert_eq!(names.key(4), Some(&7));
        assert_eq!(names.key(2), None);
    }

    #[test]
    fn a_control_looked_at_by_itself_leaves_the_others_their_numbers() {
        let mut names = ElementIds::default();
        let all = [found(7, "button", "A"), found(8, "button", "B")];
        names.snapshot(all.clone(), 999);
        // One that is known, and one from a menu that was not in the window.
        assert_eq!(ids(&names.add(Some(found(8, "button", "B")))), [2]);
        assert_eq!(ids(&names.add(Some(found(9, "button", "C")))), [3]);
        assert_eq!(names.add(Some(found(5, "group", ""))), []);
        assert_eq!(names.add(None), []);
        for (id, key) in [(1, 7), (2, 8), (3, 9)] {
            assert_eq!(names.key(id), Some(&key));
        }
        // The next look at the window decides again what there is.
        names.snapshot(all, 999);
        assert_eq!(names.key(3), None);
    }

    #[test]
    fn a_click_is_about_the_nearest_control_that_can_be_used() {
        let layers = |roles: &[&'static str]| {
            let found = roles.iter().zip(1..).map(|(role, key)| Found {
                interactive: ["button", "document"].contains(role),
                ..found(key, role, "x")
            });
            meant_by_a_click(found.collect::<Vec<_>>()).map(|found| found.key)
        };
        for (roles, meant) in [
            (&["button", "document"][..], Some(1)),
            (&["text", "button", "document"], Some(2)),
            (&["image", "group", "button"], Some(3)),
            // Text on a page is not a click on the page: its words count.
            (&["text", "document"], Some(1)),
            (&["text", "group", "document", "button"], Some(1)),
            (&["document"], Some(1)),
            // Too far out to belong together.
            (
                &[
                    "text", "group", "group", "group", "group", "group", "button",
                ],
                Some(1),
            ),
            (&[], None),
        ] {
            assert_eq!(layers(roles), meant, "{roles:?}");
        }
    }

    #[test]
    fn passwords_never_get_through() {
        let password = Found {
            value: Some("hunter2".into()),
            secure: true,
            ..found(1, "text field", "Password")
        };
        let (elements, _) = ElementIds::default().snapshot([password], 999);
        assert!(elements[0].secure);
        assert_eq!(elements[0].value, None);
    }

    #[test]
    fn a_field_for_a_code_is_as_secret_as_one_for_a_password() {
        let field = |label: &str| Found {
            value: Some("123456".into()),
            ..found(1, "text field", label)
        };
        for (label, secret) in [
            ("Verification code", true),
            ("One-time password", true),
            ("Message", false),
        ] {
            assert_eq!(secret_areas(&[field(label)]).len(), usize::from(secret));
            let (_, element) = field(label).into_element(1);
            assert_eq!(element.secure, secret, "{label}");
            assert_eq!(element.value.is_none(), secret, "{label}");
        }
        // A link is no field.
        let link = found(1, "link", "Forgot password");
        assert!(!link.into_element(1).1.secure);
    }

    #[test]
    fn what_is_pointed_out_can_be_asked_about_later() {
        let mut names = ElementIds::default();
        names.snapshot([found(7, "button", "A"), found(8, "button", "B")], 999);
        names.keep(&[1]);
        // A look at another window, and then at the first one again.
        names.snapshot([found(9, "button", "C")], 999);
        assert_eq!((names.key(1), names.key(2)), (Some(&7), None));
        let (again, _) = names.snapshot([found(7, "button", "A")], 999);
        assert_eq!(ids(&again), [1]);
        names.keep(&[]);
        names.snapshot([found(9, "button", "C")], 999);
        assert_eq!(names.key(1), None);
    }

    #[test]
    fn clutter_is_left_out() {
        let invisible = Found {
            bounds: Rect::new(0.0, 0.0, 0.0, 10.0),
            ..found(1, "button", "Hidden")
        };
        let (elements, truncated) = ElementIds::default().snapshot(
            [
                invisible,
                found(2, "group", ""),
                found(3, "button", ""),
                found(4, "text", "Hello\n  there"),
                found(4, "text", "The same control again"),
            ],
            999,
        );
        let labels: Vec<_> = elements.iter().map(|element| &*element.label).collect();
        assert_eq!(labels, ["", "Hello there"]);
        assert!(!truncated);
    }

    #[test]
    fn the_budget_is_respected() {
        let buttons = (0..100).map(|key| found(key, "button", "Four"));
        let (elements, truncated) = ElementIds::default().snapshot(buttons, 170);
        assert_eq!(elements.len(), 10);
        assert!(truncated);
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        let (elements, _) =
            ElementIds::default().snapshot([found(1, "text", &"é".repeat(500))], 999);
        assert_eq!(elements[0].label.chars().count(), LONGEST_TEXT + 1);
    }
}
