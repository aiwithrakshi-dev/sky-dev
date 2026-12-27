/// Compared without spaces, punctuation and capitals.
const PASSWORD_MANAGERS: &[&str] = &[
    "1password",
    "bitwarden",
    "dashlane",
    "enpass",
    "keepass",
    "keepassxc",
    "keeper",
    "keeperpasswordmanager",
    "lastpass",
    "nordpass",
    "protonpass",
    "roboform",
    // On macOS: the Passwords app, Keychain Access and the password prompt.
    "passwords",
    "keychainaccess",
    "securityagent",
    // The Windows prompt for a password or PIN.
    "credentialuibroker",
];

/// Whether an app shows passwords. Its windows are never captured or read.
/// `name` is the program's file name or the name shown to the user.
#[must_use]
pub fn is_password_manager(name: &str) -> bool {
    let name: String = name
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect();
    PASSWORD_MANAGERS.contains(&name.as_str())
        // Versions: "1Password 7", "KeePass2".
        || PASSWORD_MANAGERS.iter().any(|known| {
            name.strip_prefix(known)
                .is_some_and(|rest| rest.chars().all(|character| character.is_ascii_digit()))
        })
}

#[cfg(test)]
mod tests {
    use super::is_password_manager;

    #[test]
    fn password_managers_are_recognised() {
        for name in [
            "1Password",
            "1Password 7",
            "KeePassXC",
            "KeePass2",
            "Proton Pass",
            "Keychain Access",
            "Bitwarden",
        ] {
            assert!(is_password_manager(name), "{name}");
        }
        for name in ["chrome", "Notes", "Keeper of the Lost Cities", "", "Pass"] {
            assert!(!is_password_manager(name), "{name}");
        }
    }
}
