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
    if only_a_sound || !words.contains(char::is_alphanumeric) {
        return String::new();
    }
    words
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
            ("नमस्ते", "नमस्ते"),
            ("7", "7"),
        ] {
            assert_eq!(tidy(written), said, "{written:?}");
        }
    }
}
