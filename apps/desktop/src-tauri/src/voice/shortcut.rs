//! The talk key: held down while the user speaks to Sky-Dev.

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use super::{VoiceSettings, owner, talk_keys, with};
use crate::{
    models::{self, Models},
    preferences::Preferences,
};

/// The key with the system's own sign on it.
const SYSTEM_KEY: &str = if cfg!(target_os = "macos") {
    "Command"
} else {
    "Windows"
};
const SYSTEM_KEY_SHORT: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Win"
};
const ALT_KEY: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};
/// Windows takes a shortcut by what the keyboard layout prints on its key, a
/// Mac by where the key is. On a German keyboard, Y and Z differ between the
/// two.
pub const KEYS_BY_LABEL: bool = cfg!(not(target_os = "macos"));
const UNKNOWN: &str =
    "Sky-Dev does not know this shortcut. Hold Ctrl or Alt, and press one more key.";
/// With Ctrl or Command alone, these are what nearly every app copies, pastes,
/// undoes, saves and selects with.
const TAKEN: [Code; 6] = [
    Code::KeyA,
    Code::KeyC,
    Code::KeyS,
    Code::KeyV,
    Code::KeyX,
    Code::KeyZ,
];

/// Reads how the user wants to talk, and makes the talk key work. Called once,
/// when the app starts.
pub fn start(app: &AppHandle) {
    let models = app.state::<Models>();
    let mut settings = VoiceSettings::load(&models).unwrap_or_else(|error| {
        tracing::error!(%error, "could not read the voice settings");
        VoiceSettings::default()
    });
    if settings.listened_on_open.take() == Some(false)
        && let Err(error) = ask_before_listening(&models, &settings)
    {
        tracing::error!(%error, "could not take over that nobody is to be listened to");
    }
    let problem = register(app, &settings.shortcut).err();
    let owner = owner::load(&models);
    with(app, |inner| {
        inner.owner = owner;
        inner.settings = settings;
        inner.shortcut_problem = problem;
    });
}

/// Whoever did not want to be listened to as soon as Sky-Dev opens is asked before it does
/// so now. Their old answer is gone after that, so this happens once.
fn ask_before_listening(models: &Models, settings: &VoiceSettings) -> models::Result<()> {
    let mut preferences = Preferences::load(models)?;
    preferences.hears = false;
    preferences.save(models)?;
    settings.save(models)
}

/// Lets go of the talk key, so that the settings or Doctor can hear it.
pub fn suspend(app: &AppHandle) {
    release(app, &talk_keys(app));
    // From here on nobody tells us that the key came up.
    super::key(app, false);
}

/// Takes the talk key back.
pub fn resume(app: &AppHandle) {
    let shortcut = talk_keys(app);
    if app.global_shortcut().is_registered(shortcut.as_str()) {
        return;
    }
    let problem = register(app, &shortcut).err();
    with(app, |inner| inner.shortcut_problem = problem);
}

/// Makes other keys the talk key. If they cannot be used, the old ones stay.
pub fn replace(app: &AppHandle, new: &str) -> Result<(), String> {
    let old = talk_keys(app);
    release(app, &old);
    super::key(app, false);
    register(app, new).inspect_err(|_| {
        // The message of this one is about keys the user did not choose.
        let _ = register(app, &old);
    })
}

/// Checks that keys can be a talk key, and writes them the way the system
/// reads them. The error says what to choose instead.
pub fn checked(shortcut: &str) -> Result<String, String> {
    let written = shortcut
        .split('+')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("+");
    let keys: Shortcut = written.parse().map_err(|_| UNKNOWN.to_owned())?;
    // Outside a Mac, the shortcut library takes this key for the letter E.
    if KEYS_BY_LABEL && keys.key == Code::NumpadEqual {
        return Err(UNKNOWN.to_owned());
    }
    if keys.key == Code::Escape {
        return Err(
            "Esc stops a task, so it cannot be the talk key. Choose another key.".to_owned(),
        );
    }
    // A key alone, or with Shift, is how people type.
    if (keys.mods - Modifiers::SHIFT).is_empty() {
        return Err(format!(
            "Use Ctrl, Alt or the {SYSTEM_KEY} key together with another key. A key you type with would get in your way."
        ));
    }
    let one_modifier = keys.mods == Modifiers::CONTROL || keys.mods == Modifiers::SUPER;
    if one_modifier && TAKEN.contains(&keys.key) {
        return Err(
            "Most apps use these keys to copy, paste, undo, save or select everything. Choose keys that are free."
                .to_owned(),
        );
    }
    Ok(written)
}

/// The keys the way they are printed on a keyboard, for showing to the user.
pub fn name(shortcut: &str) -> String {
    shortcut
        .split('+')
        .map(|key| match key.to_ascii_uppercase().as_str() {
            "SUPER" | "CMD" | "COMMAND" => SYSTEM_KEY_SHORT,
            "ALT" | "OPTION" => ALT_KEY,
            _ => key,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn register(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _, event| {
            super::key(app, event.state() == ShortcutState::Pressed);
        })
        .map_err(|error| {
            tracing::warn!(%error, shortcut, "could not take the talk shortcut");
            format!(
                "Another app or the system already uses {}. Choose a different shortcut.",
                name(shortcut)
            )
        })
}

fn release(app: &AppHandle, shortcut: &str) {
    let shortcuts = app.global_shortcut();
    if shortcuts.is_registered(shortcut)
        && let Err(error) = shortcuts.unregister(shortcut)
    {
        tracing::error!(%error, "could not let go of the talk shortcut");
    }
}

#[cfg(test)]
mod tests {
    use super::{ALT_KEY, KEYS_BY_LABEL, SYSTEM_KEY_SHORT, checked, name};

    #[test]
    fn keys_that_work_as_a_talk_key_are_accepted() {
        for (written, read) in [
            ("Ctrl+Space", "Ctrl+Space"),
            (" ctrl + shift + KeyA ", "ctrl+shift+KeyA"),
            ("Alt+F8", "Alt+F8"),
            ("Cmd+Shift+Space", "Cmd+Shift+Space"),
            ("Super+KeyJ", "Super+KeyJ"),
            ("Control+Option+Digit1", "Control+Option+Digit1"),
            // As the settings write what the user pressed.
            ("Ctrl+Alt+J", "Ctrl+Alt+J"),
            ("Ctrl+Shift+1", "Ctrl+Shift+1"),
            ("Alt+ArrowUp", "Alt+ArrowUp"),
            // Only bare Ctrl or Command with these is what apps use.
            ("Ctrl+Shift+C", "Ctrl+Shift+C"),
            ("Alt+S", "Alt+S"),
        ] {
            assert_eq!(checked(written).as_deref(), Ok(read), "{written}");
        }
    }

    #[test]
    fn keys_that_would_get_in_the_way_are_refused() {
        for (written, reason) in [
            ("", "does not know"),
            ("+", "does not know"),
            ("Ctrl", "does not know"),
            ("Ctrl+", "does not know"),
            ("Ctrl+Shift", "does not know"),
            ("Space+Ctrl", "does not know"),
            ("Ctrl+A+B", "does not know"),
            ("Space", "get in your way"),
            ("KeyA", "get in your way"),
            ("Shift+KeyA", "get in your way"),
            ("Ctrl+Escape", "Esc stops a task"),
            ("Alt+esc", "Esc stops a task"),
            ("Ctrl+IntlBackslash", "does not know"),
            ("Ctrl+C", "Most apps use these keys"),
            ("ctrl+keyv", "Most apps use these keys"),
            ("Cmd+S", "Most apps use these keys"),
        ] {
            let refused = checked(written).unwrap_err();
            assert!(refused.contains(reason), "{written}: {refused}");
        }
    }

    #[test]
    fn a_key_the_system_would_mix_up_is_refused() {
        let equals = checked("Ctrl+NumpadEqual");
        if KEYS_BY_LABEL {
            assert!(equals.unwrap_err().contains("does not know"));
        } else {
            assert_eq!(equals.as_deref(), Ok("Ctrl+NumpadEqual"));
        }
    }

    #[test]
    fn keys_are_shown_as_they_are_printed_on_the_keyboard() {
        assert_eq!(name("Ctrl+Space"), "Ctrl+Space");
        assert_eq!(name("Ctrl+Alt+J"), format!("Ctrl+{ALT_KEY}+J"));
        assert_eq!(
            name("Control+Option+Digit1"),
            format!("Control+{ALT_KEY}+Digit1")
        );
        assert_eq!(name("Super+J"), format!("{SYSTEM_KEY_SHORT}+J"));
        assert_eq!(
            name("cmd+Shift+Space"),
            format!("{SYSTEM_KEY_SHORT}+Shift+Space")
        );
    }
}
