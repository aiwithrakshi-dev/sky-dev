//! Cleans up what a model wrote.

/// Marks that Whisper puts around what it hears besides speech, such as
/// "(door closes)" and "♪ la la ♪".
const AROUND_SOUNDS: [(char, char); 3] = [('(', ')'), ('*', '*'), ('♪', '♪')];

/// The words that were said. Empty if the model only described a sound, or
/// wrote that there was none.
pub(crate) fn tidy(text: &str) -> String {
    let text = without_brackets(text);
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let only_a_sound = AROUND_SOUNDS.iter().any(|(open, close)| {
        words
            .strip_prefix(*open)
            .and_then(|inside| inside.strip_suffix(*close))
            // Two of them with words in between are not one.
            .is_some_and(|inside| !inside.contains([*open, *close]))
    });
    // A lone mark is what is left of them.
    if only_a_sound || !words.contains(char::is_alphanumeric) || is_made_up(&words) {
        return String::new();
    }
    said_once(&words)
}

/// What a model writes when there was a sound and nobody has said anything. It has learned
/// that from the subtitles of videos.
fn is_made_up(words: &str) -> bool {
    const MADE_UP: [&str; 5] = [
        "you",
        "thanks for watching",
        "thank you for watching",
        "please subscribe",
        "subtitles by the amara.org community",
    ];
    let plain = words.to_lowercase();
    let plain = plain.trim_matches(|letter: char| !letter.is_alphanumeric());
    MADE_UP.contains(&plain)
}

/// A model may write the same sentence again and again until there is no more room. Somebody
/// who says "no, no, no" or "stop, stop" means it, so only longer ones count, and only from
/// the third time on.
fn said_once(text: &str) -> String {
    let words: Vec<&str> = text.split(' ').collect();
    let repeats = |length: &usize| {
        let mut all = words.iter().enumerate();
        all.all(|(place, word)| words.get(place % length) == Some(word))
    };
    match (2..=words.len() / 3).find(repeats) {
        Some(length) => words.into_iter().take(length).collect::<Vec<_>>().join(" "),
        None => text.to_owned(),
    }
}

/// Nobody says square brackets. Whisper writes "[BLANK_AUDIO]" in them.
fn without_brackets(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('[') {
        let Some((_, after)) = after.split_once(']') else {
            break;
        };
        kept.push_str(before);
        kept.push(' ');
        rest = after;
    }
    kept.push_str(rest);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_that_were_said_are_left() {
        for (written, said) in [
            (" Scroll down.", "Scroll down."),
            (" Open the\n  browser. ", "Open the browser."),
            (" [BLANK_AUDIO]", ""),
            ("[Music] Scroll down. [Music]", "Scroll down."),
            (" (door closes)", ""),
            (" *sighs*", ""),
            ("♪ la la ♪", ""),
            ("♪", ""),
            (" ...", ""),
            ("", ""),
            // Words with marks among them stay as they are.
            ("(quietly) Stop (please)", "(quietly) Stop (please)"),
            ("Press [ and wait", "Press [ and wait"),
            ("You", ""),
            (" Thanks for watching!", ""),
            ("Thank you.", "Thank you."),
            (
                "Scroll down. Open it. Scroll down. Open it. Scroll down. Open it. Scroll",
                "Scroll down. Open it.",
            ),
            ("No, no, no, no.", "No, no, no, no."),
            ("Go back. Go back.", "Go back. Go back."),
            ("नमस्ते", "नमस्ते"),
            ("7", "7"),
        ] {
            assert_eq!(tidy(written), said, "{written:?}");
        }
    }
}
