//! Takes API keys from the clipboard, so that they never pass through a
//! window's web page.

use secrecy::{ExposeSecret, SecretString};
use sky_providers::ProviderId;

use super::{ModelsError, Result};

const LONGEST_KEY: usize = 512;

/// Reads the key the user copied. The error says what was wrong with it.
pub fn read_key(provider: ProviderId) -> Result<SecretString> {
    let text = arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get_text())
        .map_err(|error| {
            tracing::warn!(%error, "could not read the clipboard");
            ModelsError::Told(format!(
                "There is no text on the clipboard. Copy your {} key, then press Paste key.",
                provider.name()
            ))
        })?;
    check(provider, &text).map_err(ModelsError::Told)
}

/// Empties the clipboard if it still holds the key.
pub fn forget_key(key: &SecretString) {
    let cleared = arboard::Clipboard::new().and_then(|mut clipboard| {
        if clipboard.get_text()?.trim() == key.expose_secret() {
            clipboard.clear()?;
        }
        Ok(())
    });
    if let Err(error) = cleared {
        tracing::warn!(%error, "could not clear the clipboard");
    }
}

fn check(provider: ProviderId, text: &str) -> std::result::Result<SecretString, String> {
    let name = provider.name();
    let key = text.trim();
    // Never repeats what was copied: it could be anything.
    if key.is_empty() || key.len() > LONGEST_KEY || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(format!(
            "What you copied is not a key. Copy your {name} key, then press Paste key."
        ));
    }
    let belongs_to = [
        ("sk-ant-", ProviderId::Anthropic),
        ("sk-or-", ProviderId::OpenRouter),
        // The other two start this way as well, so this comes last.
        ("sk-", ProviderId::OpenAi),
    ]
    .into_iter()
    .find(|(start, _)| key.starts_with(start))
    .map(|(_, owner)| owner);
    match (provider, belongs_to) {
        // Servers choose their own format. ElevenLabs begins its keys with "sk_", and
        // older ones with nothing in particular.
        (ProviderId::Compatible, _) | (ProviderId::ElevenLabs, None) => Ok(key.into()),
        (_, Some(owner)) if owner == provider => Ok(key.into()),
        (_, Some(owner)) => Err(format!(
            "That looks like a key for {}, not {name}. Copy your {name} key, then press Paste key.",
            owner.name()
        )),
        (_, None) => Err(format!(
            "That does not look like a {name} key. Copy your {name} key, then press Paste key."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_accepted_for_their_own_provider() {
        for (provider, key) in [
            (ProviderId::Anthropic, "sk-ant-api03-abc"),
            (ProviderId::OpenAi, " sk-proj-abc\r\n"),
            (ProviderId::OpenRouter, "sk-or-v1-abc"),
            (ProviderId::ElevenLabs, "sk_0123456789abcdef"),
            (ProviderId::ElevenLabs, "0123456789abcdef"),
            (ProviderId::Compatible, "anything-goes"),
        ] {
            let accepted = check(provider, key).unwrap();
            assert_eq!(accepted.expose_secret(), key.trim());
        }
    }

    #[test]
    fn mistakes_are_explained_without_repeating_them() {
        for (provider, text, hint) in [
            (ProviderId::OpenAi, "sk-ant-SECRET", "for Anthropic"),
            (ProviderId::Anthropic, "sk-or-SECRET", "for OpenRouter"),
            (ProviderId::OpenRouter, "sk-SECRET", "for OpenAI"),
            (ProviderId::ElevenLabs, "sk-SECRET", "for OpenAI"),
            (ProviderId::OpenAi, "SECRET", "does not look like"),
            (ProviderId::OpenAi, "sk-SECRET and more", "is not a key"),
            (ProviderId::Compatible, "SECRET\nlines", "is not a key"),
            (ProviderId::OpenAi, "", "is not a key"),
        ] {
            let message = check(provider, text).unwrap_err();
            assert!(message.contains(hint), "{message}");
            assert!(!message.contains("SECRET"), "{message}");
        }
    }
}
