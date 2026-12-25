/// Fields that are never read, and never typed into, whatever the user says.
/// Whole words. A browser tells that a field is for a password, whatever it is
/// called, but not that one is for a code from a text message.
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
    "mfa",
    "totp",
    "auth code",
    "authenticator code",
    "digit code",
    "enter code",
    "enter the code",
    "enter your code",
    "sms code",
    "access token",
    "security token",
    "ipin",
    "mpin",
    "tpin",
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
    // German. In India, a TAN is the number of a tax account.
    "code eingeben",
    "mtan",
    "sms tan",
    "tan eingeben",
    "tan nummer",
    // French, Spanish, Portuguese and Italian.
    "mot de passe",
    "code reçu",
    "code sms",
    "entrez le code",
    "saisir le code",
    "saisissez le code",
    "code de vérification",
    "code de sécurité",
    "code de confirmation",
    "code secret",
    "code à usage unique",
    "cryptogramme",
    "contraseña",
    "clave secreta",
    "clave de acceso",
    "código de verificación",
    "código de seguridad",
    "código de confirmación",
    "código sms",
    "ingresa el código",
    "ingrese el código",
    "introduce el código",
    "introduzca el código",
    "senha",
    "palavra passe",
    "código de verificação",
    "código de segurança",
    "código de confirmação",
    "digite o código",
    "insira o código",
    "codice di verifica",
    "codice di sicurezza",
    "codice di conferma",
    "inserisci il codice",
    // Polish, Czech, Turkish, Russian and Ukrainian.
    "hasło",
    "kod weryfikacyjny",
    "kod zabezpieczający",
    "kod sms",
    "wpisz kod",
    "heslo",
    "ověřovací kód",
    "zadejte kód",
    "şifre",
    "doğrulama kodu",
    "güvenlik kodu",
    "kodu girin",
    "onay kodu",
    "пароль",
    "код подтверждения",
    "проверочный код",
    "код безопасности",
    "код из смс",
    "введите код",
    "введіть код",
    "код підтвердження",
    // Indonesian, Malay and Vietnamese.
    "kata sandi",
    "kata laluan",
    "kode verifikasi",
    "masukkan kod",
    "masukkan kode",
    "mật khẩu",
    "mã xác minh",
    "mã xác nhận",
    "nhập mã",
];

/// The same in languages that put words together or write them without spaces.
/// Matched anywhere.
const SECRET_PARTS: &[&str] = &[
    // German, Dutch, Swedish, Norwegian, Danish and Finnish.
    "passwort",
    "kennwort",
    "geheimzahl",
    "kartenprüfnummer",
    "bestätigungscode",
    "sicherheitscode",
    "einmalcode",
    "zugangscode",
    "chiptan",
    "mobiletan",
    "phototan",
    "pushtan",
    "wachtwoord",
    "verificatiecode",
    "beveiligingscode",
    "lösenord",
    "verifieringskod",
    "säkerhetskod",
    "passord",
    "adgangskode",
    "bekræftelseskode",
    "bekreftelseskode",
    "sikkerhedskode",
    "sikkerhetskode",
    "salasana",
    "vahvistuskoodi",
    // Hindi and Marathi, Kannada, Tamil, Telugu, Malayalam and Bengali.
    "पासवर्ड",
    "ओटीपी",
    "सत्यापन कोड",
    "कोड डालें",
    "कोड दर्ज",
    "एटीएम पिन",
    "यूपीआई पिन",
    "ಪಾಸ್ವರ್ಡ್",
    "ಗುಪ್ತಪದ",
    "ಒಟಿಪಿ",
    "ಪರಿಶೀಲನಾ ಕೋಡ್",
    "ಕೋಡ್ ನಮೂದಿಸಿ",
    "ಎಟಿಎಂ ಪಿನ್",
    "ಯುಪಿಐ ಪಿನ್",
    "கடவுச்சொல்",
    "పాస్వర్డ్",
    "പാസ്വേഡ്",
    "পাসওয়ার্ড",
    // Chinese, Japanese and Korean.
    "密码",
    "密碼",
    "验证码",
    "驗證碼",
    "安全码",
    "安全碼",
    "パスワード",
    "暗証番号",
    "確認コード",
    "認証コード",
    "セキュリティコード",
    "コードを入力",
    "비밀번호",
    "인증번호",
    "인증 코드",
    "확인 코드",
    "코드 입력",
    // Arabic, Persian, Hebrew, Greek and Thai.
    "كلمة المرور",
    "كلمة السر",
    "رمز التحقق",
    "رمز عبور",
    "סיסמה",
    "סיסמא",
    "קוד אימות",
    "κωδικός",
    "รหัสผ่าน",
    "รหัสยืนยัน",
];

/// Whether the user can type into a control of this kind.
pub(crate) fn takes_text(role: &str) -> bool {
    // A page may ask for a code with a field for numbers.
    ["text field", "combo box", "spinner"].contains(&role)
}

/// Whether a control is a field for a password or a one-time code, by its name.
#[must_use]
pub fn is_secret_field(role: &str, label: &str) -> bool {
    takes_text(role) && names_a_secret(label)
}

/// What the other fields of an address ask for.
const PLACES: &[&str] = &[
    "city",
    "country",
    "district",
    "landmark",
    "locality",
    "post office",
    "state",
    "street",
    "taluk",
    "town",
    "village",
];

fn has_words(label: &str, wanted: &[&str]) -> bool {
    let words: Vec<&str> = label
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let label = format!(" {} ", words.join(" ").to_lowercase());
    wanted
        .iter()
        .any(|words| label.contains(&format!(" {words} ")))
}

pub(crate) fn names_a_place(label: &str) -> bool {
    has_words(label, PLACES)
}

/// Whether a field may be for a postal code in India, where it is called PIN
/// code, and is for nothing else.
pub(crate) fn names_a_postal_code(label: &str) -> bool {
    has_words(label, &["pin code"]) && {
        let rest = label.to_lowercase().replace("pin", "").replace("code", "");
        !names_a_secret(&rest)
    }
}

/// "Code" in the languages that [`SECRET_FIELDS`] and [`SECRET_PARTS`] have.
const CODE: &[&str] = &[
    "code",
    "código",
    "codice",
    "kod",
    "kód",
    "код",
    "mã",
    "कोड",
    "ಕೋಡ್",
    "码",
    "碼",
    "コード",
    "코드",
    "رمز",
    "קוד",
];
/// What a field may be called besides, and still be called nothing but "Code".
const EMPTY_WORDS: &[&str] = &["a", "enter", "here", "the", "type", "your"];

/// Whether the name of a field says that it is for a code, and not for which.
pub(crate) fn is_only_called_code(label: &str) -> bool {
    let label = label.to_lowercase();
    let mut words = label
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty() && !EMPTY_WORDS.contains(word));
    words.next().is_some_and(|word| CODE.contains(&word)) && words.next().is_none()
}

/// Whether a text is about a code for one use, such as "We have sent you a
/// verification code".
pub(crate) fn speaks_of_a_code(text: &str) -> bool {
    let lower = text.to_lowercase();
    CODE.iter().any(|code| lower.contains(code)) && names_a_secret(&lower)
}

/// Whether something with this name on it is about a password or a code.
#[must_use]
pub fn names_a_secret(label: &str) -> bool {
    // These two only say how letters are joined, and not everybody writes
    // them.
    let label = label.to_lowercase().replace(['\u{200c}', '\u{200d}'], "");
    if SECRET_PARTS.iter().any(|part| label.contains(part)) {
        return true;
    }
    let words: Vec<&str> = label
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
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
    use super::{is_password_manager, is_secret_field, names_a_secret};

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
            "MFA code",
            "SMS code",
            "6-digit code",
            "Authenticator code",
            "Enter the code",
            "MPIN",
        ] {
            for role in ["text field", "combo box", "spinner"] {
                assert!(is_secret_field(role, label), "{role} {label}");
            }
            // A link or a button of that name leads somewhere.
            assert!(!is_secret_field("link", label), "{label}");
        }
        for label in [
            "Message",
            "Shipping",
            "Opinion",
            "Code",
            "Promo code",
            "Zip code",
            "Country code",
            "TAN of the deductor",
            "Tangerine",
            "",
        ] {
            assert!(!is_secret_field("text field", label), "{label}");
        }
    }

    #[test]
    fn secrets_are_recognised_in_other_languages() {
        for label in [
            "Passwort eingeben",
            "Neues Passwort",
            "TAN eingeben",
            "pushTAN",
            "Code reçu par SMS",
            "Onay kodu",
            "यूपीआई पिन",
            "ಕೋಡ್ ನಮೂದಿಸಿ",
            "Ihr Bestätigungscode",
            "Mot de passe",
            "Contraseña",
            "Código de verificação",
            "Senha",
            "Пароль",
            "पासवर्ड डालें",
            // With and without the sign that joins the letters.
            "ಪಾಸ್\u{200c}ವರ್ಡ್",
            "ಪಾಸ್ವರ್ಡ್",
            "输入密码",
            "パスワードを入力",
            "비밀번호 입력",
            "أدخل كلمة المرور",
        ] {
            assert!(names_a_secret(label), "{label}");
        }
        for label in [
            "Desenhar",
            "Gesamtanzahl",
            "Nachricht",
            "Nom",
            "标题",
            "संदेश",
        ] {
            assert!(!names_a_secret(label), "{label}");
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
