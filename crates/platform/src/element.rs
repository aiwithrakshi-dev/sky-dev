use std::{collections::HashMap, hash::Hash, iter, mem};

use serde::Serialize;

use crate::{
    HIDDEN, Point, Rect, WindowId, is_password_manager,
    secrets::{
        is_only_called_code, is_secret_field, may_be_another_code, mentions_a_code, names_a_place,
        names_a_postal_code, speaks_of_a_code, speaks_of_another_code, takes_text,
    },
};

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
    /// The part of it that can be seen, as far as the system tells.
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
    /// Where fields for passwords and codes are, also those that nobody can
    /// use. No model gets to see them.
    pub secrets: Vec<Rect>,
}

impl WindowContents {
    /// For a window whose contents are nobody's business.
    #[must_use]
    pub fn withheld(window: WindowId, app: String) -> Self {
        // Which app somebody keeps to themselves is nobody's business either.
        let app = if is_password_manager(&app) {
            app
        } else {
            HIDDEN.to_owned()
        };
        Self {
            window,
            app,
            title: HIDDEN.to_owned(),
            elements: Vec::new(),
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
    /// All of it. A field for a long letter can be higher than the display.
    pub bounds: Rect,
    /// Where it can be seen, if something around it scrolls.
    pub view: Option<Rect>,
    pub enabled: bool,
    pub focused: bool,
    pub on: Option<bool>,
    pub secure: bool,
    /// For a postal code, a discount or a booking, whatever its name says. Only
    /// [`ElementIds`] knows.
    pub ordinary: bool,
}

impl<K> Found<K> {
    /// Whether the system knows it as a field for a password, or its name says
    /// that it is one for a password or a code.
    fn is_secret(&self) -> bool {
        self.secure || !self.ordinary && is_secret_field(self.role, &self.label)
    }

    /// Shortens long texts, and drops the value of a secret field.
    fn into_element(self, id: u32) -> (K, Element) {
        let secure = self.is_secret();
        let bounds = self
            .view
            .map_or(self.bounds, |view| self.bounds.within(&view));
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
            bounds,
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

/// Fields for passwords and codes that are remembered. The oldest are
/// forgotten.
const MOST_SECRETS: usize = 50;
/// Boxes in a row that are for a code, if they have no name.
const FEWEST_DIGITS: usize = 3;

/// Gives controls short, stable numbers.
#[derive(Debug)]
pub struct ElementIds<K> {
    known: HashMap<K, u32>,
    /// These stay known, whatever the next snapshot has.
    kept: Vec<u32>,
    secrets: Vec<Secret<K>>,
    /// Fields for a code that is nobody's secret. An address may be longer than
    /// the window, so they stay known when the rest of it is out of sight.
    ordinary: Vec<(K, String)>,
    last: u32,
}

/// A field that was for a password or a code when it was last looked at.
#[derive(Debug)]
struct Secret<K> {
    key: K,
    /// The next page may ask for something else in the same place.
    label: String,
    /// Where it was the last time that its window was read. `None` if it was
    /// not there.
    place: Option<Rect>,
}

impl<K> Default for ElementIds<K> {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
            kept: Vec::new(),
            secrets: Vec::new(),
            ordinary: Vec::new(),
            last: 0,
        }
    }
}

impl<K: Eq + Hash + Clone> ElementIds<K> {
    /// The places of all the fields for passwords and codes in a window. One
    /// that was a field for a password still is, whatever the system says now:
    /// some pages turn it into an ordinary one to show what was typed. Call
    /// with everything that was found, before [`snapshot`](Self::snapshot).
    pub fn secrets(&mut self, found: &mut [Found<K>]) -> Vec<Rect> {
        self.look_around(found);
        for item in &mut *found {
            self.recognise(item);
        }
        let areas: Vec<Rect> = found
            .iter()
            .filter(|item| item.is_secret())
            .map(|item| item.bounds)
            .collect();
        // Some pages write the digits themselves, over a field that nobody sees.
        let is_a_digit = |text: &str| {
            let text = text.trim();
            text.chars().count() == 1 || text.chars().all(|c| c.is_ascii_digit() || c == ' ')
        };
        for item in found.iter_mut().filter(|item| item.role == "text") {
            let middle = item.bounds.center();
            if is_a_digit(&item.label) && areas.iter().any(|area| area.contains(middle)) {
                item.label.clear();
                item.value = None;
            }
        }
        // Whatever comes to this place next has nothing to do with it.
        for secret in &mut self.secrets {
            secret.place = secret.place.filter(|place| areas.contains(place));
        }
        areas
    }

    /// Many fields do not say themselves what they are for. The rest of the
    /// window does.
    fn look_around(&mut self, found: &mut [Found<K>]) {
        let fields = || found.iter().filter(|item| takes_text(item.role));
        let texts = || found.iter().filter(|item| !takes_text(item.role));
        // Many pages say above it which code they want, and call the field only
        // "Code". A shop calls one for a discount like that as well.
        let sends_codes = texts().any(|item| speaks_of_a_code(&item.label));
        let has_others = !sends_codes && texts().any(|item| speaks_of_another_code(&item.label));
        // Beside a city and a state, a PIN code is what other countries call a
        // postal code.
        let is_an_address =
            fields().any(|item| names_a_place(&item.label) && !names_a_postal_code(&item.label));
        let is_ordinary = |item: &Found<K>| {
            is_an_address && names_a_postal_code(&item.label)
                || has_others && may_be_another_code(&item.label)
        };
        for item in fields().filter(|item| is_ordinary(item)) {
            let known = (item.key.clone(), item.label.clone());
            if !self.ordinary.contains(&known) {
                self.ordinary.push(known);
            }
        }
        let too_many = self.ordinary.len().saturating_sub(MOST_SECRETS);
        self.ordinary.drain(..too_many);

        if !sends_codes {
            return;
        }
        for item in fields().filter(|item| may_be_another_code(&item.label)) {
            self.ordinary.retain(|(key, _)| *key != item.key);
        }
        // Others have a box for each digit, often without any name.
        let nameless: Vec<Rect> = fields()
            .filter(|item| item.label.trim().is_empty())
            .map(|item| item.bounds)
            .collect();
        let is_a_box = |bounds: &Rect| {
            let near = |one: f64, other: f64| (one - other).abs() <= 2.0;
            let is_beside =
                |other: &&Rect| near(other.y, bounds.y) && near(other.width, bounds.width);
            nameless.len() == 1 || nameless.iter().filter(is_beside).count() >= FEWEST_DIGITS
        };
        for item in found.iter_mut().filter(|item| takes_text(item.role)) {
            let is_nameless = item.label.trim().is_empty();
            item.secure |= is_only_called_code(&item.label)
                || mentions_a_code(&item.label)
                || is_nameless && is_a_box(&item.bounds);
        }
    }

    /// Knows a field for a password or a code again, by itself or because it
    /// is exactly where one was, and remembers it.
    fn recognise(&mut self, item: &mut Found<K>) {
        if !takes_text(item.role) {
            return;
        }
        item.ordinary = self
            .ordinary
            .iter()
            .any(|(key, label)| *key == item.key && *label == item.label);
        item.secure |= !item.ordinary
            && self.secrets.iter().any(|secret| {
                secret.label == item.label
                    && (secret.key == item.key || secret.place == Some(item.bounds))
            });
        if !item.is_secret() {
            return;
        }
        // Many hidden fields have no size and are all in the same place.
        let place = item.bounds.has_size().then_some(item.bounds);
        self.secrets.retain(|secret| secret.key != item.key);
        if self.secrets.len() == MOST_SECRETS {
            self.secrets.remove(0);
        }
        self.secrets.push(Secret {
            key: item.key.clone(),
            label: item.label.clone(),
            place,
        });
    }

    /// A control that was looked at again, as it is now.
    pub fn again(&mut self, id: u32, mut found: Found<K>) -> Element {
        self.recognise(&mut found);
        found.into_element(id).1
    }

    /// The control with this number, if the latest snapshot had it, it was
    /// added since, or it is kept.
    #[must_use]
    pub fn key(&self, id: u32) -> Option<&K> {
        self.known
            .iter()
            .find_map(|(key, known)| (*known == id).then_some(key))
    }

    /// Keeps what can be seen, and used or read.
    pub fn snapshot(&mut self, found: impl IntoIterator<Item = Found<K>>) -> Vec<Element> {
        let mut seen = HashMap::new();
        let mut elements = Vec::new();

        for item in found {
            let Some((key, mut element)) = useful(item) else {
                continue;
            };
            if seen.contains_key(&key) {
                continue;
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
        elements
    }

    /// Controls that are pointed out on the screen can still be asked about
    /// after a look at another window. Replaces what was said before.
    pub fn keep(&mut self, ids: &[u32]) {
        ids.clone_into(&mut self.kept);
    }

    /// Takes in a control that was looked at by itself. Those of the latest
    /// snapshot can still be used. Empty if there is nothing to say about it.
    pub fn add(&mut self, found: Option<Found<K>>) -> Vec<Element> {
        let found = found.map(|mut found| {
            self.recognise(&mut found);
            found
        });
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
    let interactive = item.interactive;
    let (key, element) = item.into_element(0);
    let has_text = !element.label.is_empty() || element.value.is_some();
    (element.bounds.has_size() && (interactive || has_text)).then_some((key, element))
}

/// A control higher than this is asked about in more than one place, in screen
/// units.
const HIGH: f64 = 60.0;

/// What a click at some place would reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The control that is asked about, or something on it.
    Control,
    /// Something that it is in, or nobody knows. Not every app tells what it is
    /// made of.
    Around,
    Other,
}

/// A place where a click reaches a control. One that is certain comes first.
pub fn place_to_click(bounds: Rect, hit: impl Fn(Point) -> Hit) -> Option<Point> {
    let mut around = None;
    for place in places_to_look(bounds) {
        match hit(place) {
            Hit::Control => return Some(place),
            Hit::Around => around = around.or(Some(place)),
            Hit::Other => {}
        }
    }
    around
}

/// Where to look whether something lies over a control: in the middle of what
/// can be seen of it, and nearer to its ends if it is high.
pub fn places_to_look(bounds: Rect) -> impl Iterator<Item = Point> {
    let middle = bounds.center();
    let others = (bounds.height > HIGH).then_some([0.15, 0.85, 0.3, 0.7]);
    let others = others
        .into_iter()
        .flatten()
        .map(move |part| Point::new(middle.x, bounds.y + bounds.height * part));
    iter::once(middle).chain(others)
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
            view: None,
            enabled: true,
            focused: false,
            on: None,
            secure: false,
            ordinary: false,
        }
    }

    fn ids(elements: &[Element]) -> Vec<u32> {
        elements.iter().map(|element| element.id).collect()
    }

    #[test]
    fn ids_are_stable_and_never_reused() {
        let mut names = ElementIds::default();
        let first = names.snapshot([found(7, "button", "A"), found(8, "button", "B")]);
        let second = names.snapshot([found(8, "button", "B"), found(9, "button", "C")]);
        let third = names.snapshot([found(7, "button", "A")]);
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
        names.snapshot(all.clone());
        // One that is known, and one from a menu that was not in the window.
        assert_eq!(ids(&names.add(Some(found(8, "button", "B")))), [2]);
        assert_eq!(ids(&names.add(Some(found(9, "button", "C")))), [3]);
        assert_eq!(names.add(Some(found(5, "group", ""))), []);
        assert_eq!(names.add(None), []);
        for (id, key) in [(1, 7), (2, 8), (3, 9)] {
            assert_eq!(names.key(id), Some(&key));
        }
        // The next look at the window decides again what there is.
        names.snapshot(all);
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
        let elements = ElementIds::default().snapshot([password]);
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
            let areas = ElementIds::default().secrets(&mut [field(label)]);
            assert_eq!(areas.len(), usize::from(secret));
            let (_, element) = field(label).into_element(1);
            assert_eq!(element.secure, secret, "{label}");
            assert_eq!(element.value.is_none(), secret, "{label}");
        }
        // A link is no field.
        let link = found(1, "link", "Forgot password");
        assert!(!link.into_element(1).1.secure);
    }

    #[test]
    fn a_page_says_which_code_it_wants() {
        for (label, text, is_secret) in [
            (
                "Code",
                "A text message with a 6-digit verification code was just sent to you",
                true,
            ),
            (
                "Enter a code",
                "Get a verification code from your app",
                true,
            ),
            (
                "Code *",
                "Wir haben Ihnen einen Bestätigungscode geschickt",
                true,
            ),
            ("Code", "We have sent a code to ana@example.com", true),
            (
                "Enter the code",
                "We have sent a code to ana@example.com",
                true,
            ),
            ("Digit 2", "We have sent a 6-digit code to your phone", true),
            ("Confirmation code", "Manage your booking", false),
            ("Confirmation code", "Confirm the transfer", true),
            ("Enter code", "Add a gift card or promotion code", false),
            ("Enter code", "Check your phone", true),
            ("Digit 2", "Your lucky number", false),
            ("Code", "Do you have a coupon? Enter it here", false),
            // A shop with a place to sign in.
            ("Code", "Forgot your password?", false),
            (
                "Referral code",
                "We have sent you a verification code",
                false,
            ),
        ] {
            let mut page = [found(1, "text", text), found(2, "text field", label)];
            let mut names = ElementIds::default();
            let areas = names.secrets(&mut page);
            assert_eq!(areas.len(), usize::from(is_secret), "{label}: {text}");
            let field = names.snapshot(page).remove(1);
            assert_eq!(field.secure, is_secret, "{label}: {text}");
            // Also if it is looked at by itself later.
            let field = names.add(Some(found(2, "text field", label))).remove(0);
            assert_eq!(field.secure, is_secret, "{label}: {text}");
        }
    }

    #[test]
    fn a_row_of_boxes_is_for_a_code_if_the_page_says_so() {
        for (text, boxes, black) in [
            ("We have sent a 6-digit code to your phone", 6, 6),
            ("Enter OTP", 6, 6),
            ("Choose your seats", 6, 0),
            ("Enter OTP", 1, 1),
            // Two fields without a name may be anything.
            ("Enter OTP", 2, 0),
        ] {
            let field = |key: u32| Found {
                value: Some("4".into()),
                // Not all of them are exactly as wide.
                bounds: Rect::new(f64::from(key) * 50.0, 40.0, 40.0 + f64::from(key % 2), 40.0),
                ..found(key, "text field", "")
            };
            let mut page = vec![found(0, "text", text)];
            page.extend((1..=boxes).map(field));
            let areas = ElementIds::default().secrets(&mut page);
            assert_eq!(areas.len(), black, "{text}: {boxes}");
        }
    }

    #[test]
    fn digits_that_a_page_draws_over_the_field_are_not_read() {
        let at = |key: u32, label: &str, x, width| Found {
            bounds: Rect::new(x, 40.0, width, 40.0),
            ..found(key, "text", label)
        };
        let mut page = vec![
            at(1, "Enter it here", 0.0, 300.0),
            at(2, "4", 10.0, 20.0),
            at(3, "829", 40.0, 60.0),
            // Below the field.
            Found {
                bounds: Rect::new(10.0, 100.0, 20.0, 20.0),
                ..found(4, "text", "5")
            },
            Found {
                bounds: Rect::new(0.0, 40.0, 300.0, 40.0),
                ..found(5, "text field", "One-time code")
            },
        ];
        let mut names = ElementIds::default();
        names.secrets(&mut page);
        let labels: Vec<String> = names
            .snapshot(page)
            .into_iter()
            .map(|element| element.label)
            .collect();
        assert_eq!(labels, ["Enter it here", "5", "One-time code"]);
    }

    #[test]
    fn a_shop_may_ask_for_another_code_later() {
        let mut names = ElementIds::default();
        let mut look = |text: &str| {
            let mut page = [
                found(1, "text", text),
                Found {
                    bounds: Rect::new(0.0, 40.0, 200.0, 30.0),
                    ..found(2, "text field", "Enter code")
                },
            ];
            names.secrets(&mut page).len()
        };
        assert_eq!(look("Have a promo code?"), 0);
        // The text is out of sight.
        assert_eq!(look("Your cart"), 0);
        assert_eq!(look("We have sent a code to your phone"), 1);
    }

    #[test]
    fn an_address_may_be_longer_than_the_window() {
        let at = |key: u32, label: &str, y| Found {
            bounds: Rect::new(0.0, y, 200.0, 30.0),
            ..found(key, "text field", label)
        };
        let mut names = ElementIds::default();
        let mut look = |mut fields: Vec<Found<u32>>| names.secrets(&mut fields).len();
        // The city is still below the window.
        assert_eq!(
            look(vec![at(1, "PIN code", 100.0), at(2, "Phone", 200.0)]),
            1
        );
        let all = vec![
            at(2, "Phone", 0.0),
            at(1, "PIN code", 100.0),
            at(3, "City", 200.0),
        ];
        assert_eq!(look(all), 0);
        // And now it is above it.
        assert_eq!(look(vec![at(1, "PIN code", 10.0), at(2, "Phone", 90.0)]), 0);
        // The next page asks for something else in the same place.
        assert_eq!(look(vec![at(1, "Enter OTP", 10.0)]), 1);
    }

    #[test]
    fn the_next_page_may_ask_for_something_else_in_the_same_place() {
        let mut names = ElementIds::default();
        let password = Found {
            secure: true,
            ..found(1, "text field", "Create a password")
        };
        assert_eq!(names.secrets(&mut [password]).len(), 1);
        let mut next = [found(2, "text field", "First name")];
        assert_eq!(names.secrets(&mut next).len(), 0);
    }

    #[test]
    fn a_pin_code_beside_a_city_is_a_postal_code() {
        let form = |labels: &[&str]| -> Vec<Found<u32>> {
            let fields = labels.iter().zip(1..).map(|(label, key)| Found {
                value: Some("560001".into()),
                bounds: Rect::new(0.0, f64::from(key) * 40.0, 200.0, 30.0),
                ..found(key, "text field", label)
            });
            fields.collect()
        };
        for (labels, is_secret) in [
            (&["PIN code", "City", "State"][..], false),
            (&["Pin code *", "Town/Village", "District"], false),
            // Nothing says that it is an address.
            (&["PIN code"], true),
            (&["PIN code", "Email address"], true),
            (&["PIN code", "City"], false),
            (&["PIN code", "Name", "Phone", "Address"], false),
            // These are secrets wherever they are.
            (&["PIN", "City", "State"], true),
            (&["UPI PIN code or password", "City", "State"], true),
        ] {
            let mut names = ElementIds::default();
            let mut fields = form(labels);
            let areas = names.secrets(&mut fields);
            assert_eq!(areas.len(), usize::from(is_secret), "{labels:?}");
            let first = names.snapshot(fields.clone()).remove(0);
            assert_eq!(first.secure, is_secret, "{labels:?}");
            // The same if it is asked about by itself.
            let field = fields.remove(0);
            assert_eq!(names.again(1, field.clone()).secure, is_secret);
            assert_eq!(names.add(Some(field))[0].secure, is_secret);
        }
    }

    #[test]
    fn a_password_that_the_page_shows_is_still_one() {
        let at = |x| Rect::new(x, 50.0, 200.0, 30.0);
        let field = |key, x, secure| Found {
            value: Some("hunter2".into()),
            bounds: at(x),
            secure,
            ..found(key, "text field", "Losung")
        };
        let look = |names: &mut ElementIds<u32>, mut found: Vec<Found<u32>>| {
            let areas = names.secrets(&mut found);
            let elements = names.snapshot(found);
            (areas, elements)
        };
        let mut names = ElementIds::default();
        look(
            &mut names,
            vec![field(1, 10.0, true), field(2, 300.0, false)],
        );

        // The user presses the eye. The same field, which has moved a little.
        let (areas, elements) = look(
            &mut names,
            vec![field(1, 12.0, false), field(2, 300.0, false)],
        );
        assert_eq!(areas, [at(12.0)]);
        assert_eq!(elements[0].value, None);
        assert!(elements[0].secure);
        assert_eq!(elements[1].value.as_deref(), Some("hunter2"));
        // Asked about by itself.
        assert!(names.again(1, field(1, 12.0, false)).secure);
        assert!(names.add(Some(field(1, 12.0, false)))[0].secure);

        // Another field, built in its place.
        let (areas, elements) = look(&mut names, vec![field(3, 12.0, false)]);
        assert_eq!(areas, [at(12.0)]);
        assert!(elements[0].secure);
        // It is known by itself from now on, wherever it is.
        let (areas, _) = look(&mut names, vec![field(3, 40.0, false)]);
        assert_eq!(areas, [at(40.0)]);

        // The next page has nothing there, and the one after it a search.
        assert_eq!(look(&mut names, Vec::new()).0, []);
        let (areas, elements) = look(&mut names, vec![field(4, 40.0, false)]);
        assert_eq!(areas, []);
        assert!(!elements[0].secure);
    }

    #[test]
    fn hidden_fields_are_not_all_the_same_one() {
        let hidden = |key, secure| Found {
            bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
            secure,
            ..found(key, "text field", "")
        };
        let mut names = ElementIds::default();
        let mut found = [hidden(1, true), hidden(2, false)];
        names.secrets(&mut found);
        assert!(!found[1].secure);
        assert!(!names.again(2, hidden(2, false)).secure);
    }

    #[test]
    fn what_is_pointed_out_can_be_asked_about_later() {
        let mut names = ElementIds::default();
        names.snapshot([found(7, "button", "A"), found(8, "button", "B")]);
        names.keep(&[1]);
        // A look at another window, and then at the first one again.
        names.snapshot([found(9, "button", "C")]);
        assert_eq!((names.key(1), names.key(2)), (Some(&7), None));
        let again = names.snapshot([found(7, "button", "A")]);
        assert_eq!(ids(&again), [1]);
        names.keep(&[]);
        names.snapshot([found(9, "button", "C")]);
        assert_eq!(names.key(1), None);
    }

    #[test]
    fn clutter_is_left_out() {
        let invisible = Found {
            bounds: Rect::new(0.0, 0.0, 0.0, 10.0),
            ..found(1, "button", "Hidden")
        };
        let elements = ElementIds::default().snapshot([
            invisible,
            found(2, "group", ""),
            found(3, "button", ""),
            found(4, "text", "Hello\n  there"),
            found(4, "text", "The same control again"),
        ]);
        let labels: Vec<_> = elements.iter().map(|element| &*element.label).collect();
        assert_eq!(labels, ["", "Hello there"]);
    }

    #[test]
    fn a_control_is_where_it_can_be_seen() {
        // A long letter in a box that scrolls.
        let letter = Found {
            bounds: Rect::new(100.0, -500.0, 700.0, 1536.0),
            ..found(1, "text field", "Message")
        };
        let below = Found {
            bounds: Rect::new(100.0, 900.0, 700.0, 30.0),
            ..found(2, "button", "Older")
        };
        let around = Rect::new(90.0, 300.0, 720.0, 160.0);
        let in_view = |found: Found<u32>| Found {
            view: Some(around),
            ..found
        };
        let mut names = ElementIds::default();
        let all = [letter.clone(), below.clone()].map(in_view);
        let elements = names.snapshot(all);
        let seen = Rect::new(100.0, 300.0, 700.0, 160.0);
        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].bounds, seen);
        // One that was in view a moment ago has no size now.
        let now = names.again(2, in_view(below));
        assert!(!now.bounds.has_size());

        // A password is black in the pictures wherever it may be.
        let password = Found {
            secure: true,
            ..in_view(letter.clone())
        };
        let areas = names.secrets(&mut [password]);
        assert_eq!(areas, [letter.bounds]);
    }

    #[test]
    fn a_high_control_is_looked_at_in_more_than_one_place() {
        let places = |height| {
            places_to_look(Rect::new(10.0, 100.0, 80.0, height))
                .map(|place| (place.x, place.y))
                .collect::<Vec<_>>()
        };
        assert_eq!(places(20.0), [(50.0, 110.0)]);
        let high = [200.0, 130.0, 270.0, 160.0, 240.0].map(|y| (50.0, y));
        assert_eq!(places(200.0), high);

        // A page is around a letter of which only the beginning is in view.
        let letter = Rect::new(10.0, 100.0, 80.0, 200.0);
        let view = Rect::new(0.0, 100.0, 100.0, 50.0);
        let hit = |place| {
            if view.contains(place) {
                Hit::Control
            } else {
                Hit::Around
            }
        };
        let at = |y| Some(Point::new(50.0, y));
        assert_eq!(place_to_click(letter, hit), at(130.0));
        // Not every app says more than that.
        assert_eq!(place_to_click(letter, |_| Hit::Around), at(200.0));
        assert_eq!(place_to_click(letter, |_| Hit::Other), None);
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        let elements = ElementIds::default().snapshot([found(1, "text", &"é".repeat(500))]);
        assert_eq!(elements[0].label.chars().count(), LONGEST_TEXT + 1);
    }
}
