use std::{collections::HashMap, hash::Hash};

use serde::Serialize;

use crate::{Rect, WindowId};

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
    /// A password field. `value` is always `None`.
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
    pub secure: bool,
}

impl<K> Found<K> {
    /// Shortens long texts, and drops the value of a password field.
    pub fn into_element(self, id: u32) -> (K, Element) {
        let label = shorten(&self.label);
        let value = self
            .value
            .filter(|_| !self.secure)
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
            secure: self.secure,
        };
        (self.key, element)
    }
}

/// Gives controls short, stable numbers.
#[derive(Debug)]
pub struct ElementIds<K> {
    known: HashMap<K, u32>,
    last: u32,
}

impl<K> Default for ElementIds<K> {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
            last: 0,
        }
    }
}

impl<K: Eq + Hash> ElementIds<K> {
    /// The control with this number, if the latest snapshot had it.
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
            let visible = item.bounds.width >= 1.0 && item.bounds.height >= 1.0;
            let interactive = item.interactive;
            let (key, mut element) = item.into_element(0);
            let has_text = !element.label.is_empty() || element.value.is_some();
            if !visible || !(interactive || has_text) || seen.contains_key(&key) {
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

            element.id = self.known.get(&key).copied().unwrap_or_else(|| {
                self.last += 1;
                self.last
            });
            seen.insert(key, element.id);
            elements.push(element);
        }

        self.known = seen;
        (elements, truncated)
    }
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
