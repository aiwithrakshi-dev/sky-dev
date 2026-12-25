/// Fields that are never read, and never typed into, whatever the user says.
const SECRET_FIELDS: &[&str] = &[
    "password",
    "passwords",
    "passcode",
    "passphrase",
    "pass phrase",
    "pin",
    "pin code",
    "otp",
    "one time code",
    "one time password",
    "one time passcode",
    "verification code",
    "security code",
    "authentication code",
    "access code",
    "confirmation code",
    "login code",
    "sign in code",
    "2fa",
    "two factor",
    "recovery code",
    "backup code",
    "recovery key",
    "secret key",
    "private key",
    "seed phrase",
    "api key",
    "cvv",
    "cvc",
    "cvv2",
    "card code",
];

/// Whether a control is a field for a password or a one-time code, by its name.
pub(crate) fn is_secret_field(role: &str, label: &str) -> bool {
    ["text field", "combo box"].contains(&role) && names_a_secret(label)
}

/// Whether something with this name on it is about a password or a code.
#[must_use]
pub fn names_a_secret(label: &str) -> bool {
    let words: Vec<String> = label
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let label = format!(" {} ", words.join(" "));
    SECRET_FIELDS
        .iter()
        .any(|secret| label.contains(&format!(" {secret} ")))
}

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
    use super::{is_password_manager, is_secret_field};

    #[test]
    fn fields_for_passwords_and_codes_are_recognised() {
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
            assert!(is_secret_field("text field", label), "{label}");
            // A link or a button of that name leads somewhere.
            assert!(!is_secret_field("link", label), "{label}");
        }
        for label in ["Message", "Shipping", "Opinion", "Code", ""] {
            assert!(!is_secret_field("text field", label), "{label}");
        }
    }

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
