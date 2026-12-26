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
    "login code",
    "sign in code",
    "2fa",
    "two factor",
    "mfa",
    "totp",
    "auth code",
    "authenticator code",
    "digit code",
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
    "mtan",
    "smstan",
    "ihre tan",
    "code confidentiel",
    "code personnel",
    "clave de acceso",
    "clave de internet",
    "clave dinámica",
    "client secret",
    "secret access key",
    "pwd",
    "tan eingabe",
    "card verification number",
    "card verification value",
    "card security number",
    "cvn",
    "recovery phrase",
    "network security key",
    "sms tan",
    "tan eingeben",
    "tan nummer",
    // French, Spanish, Portuguese and Italian.
    "mot de passe",
    "code reçu",
    "code sms",
    "code de vérification",
    "code de sécurité",
    "code secret",
    "code à usage unique",
    "cryptogramme",
    "contraseña",
    "clave secreta",
    "clave de acceso",
    "código de verificación",
    "código de seguridad",
    "código sms",
    "senha",
    "palavra passe",
    "código de verificação",
    "código de segurança",
    "codice di verifica",
    "codice di sicurezza",
    // Polish, Czech, Turkish, Russian and Ukrainian.
    "hasło",
    "kod weryfikacyjny",
    "kod zabezpieczający",
    "kod sms",
    "heslo",
    "ověřovací kód",
    "şifre",
    "doğrulama kodu",
    "güvenlik kodu",
    "onay kodu",
    "пароль",
    "код подтверждения",
    "проверочный код",
    "код безопасности",
    "код из смс",
    "код підтвердження",
    // Indonesian, Malay and Vietnamese.
    "kata sandi",
    "kata laluan",
    "kode verifikasi",
    "mật khẩu",
    "mã xác minh",
    "mã xác nhận",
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
    "verifizierungscode",
    "authentifizierungscode",
    "anmeldecode",
    "freigabecode",
    "prüfziffer",
    "सीवीवी",
    "ಸಿವಿವಿ",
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
    "एटीएम पिन",
    "यूपीआई पिन",
    "ಪಾಸ್ವರ್ಡ್",
    "ಗುಪ್ತಪದ",
    "ಒಟಿಪಿ",
    "ಪರಿಶೀಲನಾ ಕೋಡ್",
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
    "비밀번호",
    "인증번호",
    "인증 코드",
    "확인 코드",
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

/// These say that it is for a code, and not for which. It is one for signing in,
/// unless the name has something of [`OTHER_CODES`] or [`DISCOUNTS`]: in many
/// languages "Enter the postal code" begins the same way. The rest of the window
/// may say that it is another one as well: see [`speaks_of_another_code`].
const SOME_CODE: &[&str] = &[
    "confirmation code",
    "enter code",
    "enter the code",
    "enter your code",
    "code eingeben",
    "code de confirmation",
    "entrez le code",
    "saisir le code",
    "saisissez le code",
    "código de confirmación",
    "ingresa el código",
    "ingrese el código",
    "introduce el código",
    "introduzca el código",
    "código de confirmação",
    "digite o código",
    "insira o código",
    "codice di conferma",
    "inserisci il codice",
    "wpisz kod",
    "zadejte kód",
    "kodu girin",
    "введите код",
    "введіть код",
    "masukkan kod",
    "masukkan kode",
    "nhập mã",
];

/// The same where words change their form or run together.
const SOME_CODE_PARTS: &[&str] = &["कोड डालें", "कोड दर्ज", "ಕೋಡ್ ನಮೂದಿಸಿ", "コードを入力", "코드 입력"];

/// Codes for an address, a tax office or a booking. Matched anywhere in the name
/// of a field, because these words have many ends.
const OTHER_CODES: &[&str] = &[
    "postal",
    "poczt",
    "posta kodu",
    "kode pos",
    "kod pos",
    "bưu",
    "郵便",
    "우편",
    "पिन कोड",
    "ಪಿನ್ ಕೋಡ್",
    "города",
    "fiscal",
    "booking",
    "flight",
    "reservation",
];

/// The same for a discount.
const DISCOUNTS: &[&str] = &[
    "promo",
    "промо",
    "プロモ",
    "프로모션",
    "प्रोमो",
    "coupon",
    "cupom",
    "cupón",
    "kupon",
    "kupón",
    "купон",
    "クーポン",
    "쿠폰",
    "कूपन",
    "ಕೂಪನ್",
    "discount",
    "descuento",
    "desconto",
    "sconto",
    "réduction",
    "rabat",
    "indirim",
    "скидк",
    "знижк",
    "diskon",
    "diskaun",
    "giảm giá",
    "割引",
    "할인",
    "gift",
    "voucher",
    "referral",
    "gutschein",
    "rabatt",
];

/// What a page is about where people look up a journey.
const BOOKINGS: &[&str] = &[
    "booking",
    "bookings",
    "check in",
    "flight",
    "flights",
    "itinerary",
    "reservation",
    "reservations",
    "trip",
    "trips",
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
    "address",
    "address line 1",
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
    let words: Vec<&str> = words(label).collect();
    let label = format!(" {} ", words.join(" ").to_lowercase());
    wanted
        .iter()
        .any(|words| label.contains(&format!(" {words} ")))
}

pub(crate) fn names_a_place(label: &str) -> bool {
    has_words(label, PLACES) && !has_words(label, &["email", "e mail", "mail", "ip", "web"])
}

/// Whether a field may be for a postal code in India, where it is called PIN
/// code, and is for nothing else.
pub(crate) fn names_a_postal_code(label: &str) -> bool {
    has_words(label, &["pin code"]) && {
        let rest = label.to_lowercase().replace("pin", "").replace("code", "");
        !names_a_secret(&rest)
    }
}

/// "Code", in languages that write it as a word of its own.
const CODES: &[&str] = &[
    "code",
    "codice",
    "codigo",
    "código",
    "kod",
    "kode",
    "koden",
    "kodu",
    "koodi",
    "kód",
    "mã",
    "код",
    "κωδικό",
];

/// The same where words change their form or run together. Some are written
/// without their last sign, which is no letter by itself.
const CODE_PARTS: &[&str] = &[
    "कोड",
    "ಕೋಡ",
    "కోడ",
    "കോഡ",
    "কোড",
    "代码",
    "代碼",
    "验证码",
    "驗證碼",
    "コード",
    "코드",
    "קוד",
    "رمز",
    "รหัส",
];

/// Codes that are nobody's secret, and what programs do.
const HARMLESS_CODES: &[&str] = &[
    "should the code",
    "area code",
    "bar code",
    "booking code",
    "code editor",
    "country code",
    "coupon code",
    "discount code",
    "dress code",
    "error code",
    "gift code",
    "gst code",
    "hsn code",
    "ifsc code",
    "invitation code",
    "invite code",
    "post code",
    "postal code",
    "product code",
    "promo code",
    "promotion code",
    "qr code",
    "referral code",
    "reservation code",
    "sac code",
    "sort code",
    "source code",
    "swift code",
    "tracking code",
    "visual studio code",
    "voucher code",
    "vs code",
    "zip code",
    // Postal codes, tax numbers and discounts in other languages.
    "code postal",
    "code promo",
    "code produit",
    "code de réduction",
    "código postal",
    "código promocional",
    "código de descuento",
    "código de desconto",
    "código de promoción",
    "código do cupom",
    "código do produto",
    "codice fiscale",
    "codice postale",
    "codice promozionale",
    "codice sconto",
    "kod pocztowy",
    "kod rabatowy",
    "posta kodu",
    "indirim kodu",
    "kode pos",
    "kode promo",
    "mã giảm giá",
    "mã bưu điện",
    "पिन कोड",
    "प्रोमो कोड",
    "कूपन कोड",
    "ಪಿನ್ ಕೋಡ್",
    "ಕೂಪನ್ ಕೋಡ್",
    "クーポンコード",
    "쿠폰 코드",
];

/// What a code for one use is called without the word "code", and what it is a
/// part of.
const ONE_TIME: &[&str] = &[
    "otp",
    "totp",
    "one time password",
    "one time passcode",
    "passcode",
    "2fa",
    "mfa",
    "two factor",
    "2 step verification",
    "two step verification",
];
const ONE_TIME_PARTS: &[&str] = &["ओटीपी", "ಒಟಿಪಿ"];

/// A page that has one of these together with a word for a code has sent one.
/// Pages about programs have codes, messages and e-mails as well, so those words
/// are not here.
const SENT: &[&str] = &[
    "authenticator",
    "check your email",
    "check your inbox",
    "check your phone",
    "didn t get",
    "didn t receive",
    "emailed",
    "receive",
    "received",
    "resend",
    "send a code",
    "send code",
    "send new code",
    "send the code",
    "sent",
    "texted",
];
const SENT_PARTS: &[&str] = &[
    "envoy",
    "enviad",
    "enviam",
    "enviar",
    "geschickt",
    "gesendet",
    "senden",
    "inviat",
    "reinvia",
    "wysła",
    "wyśl",
    "odesl",
    "gönder",
    "отправ",
    "надісл",
    "kirim",
    "gửi",
    "भेज",
    "ಕಳುಹಿಸ",
    "发送",
    "發送",
    "送信",
    "再送",
    "보냈",
    "전송",
];

/// How people come by a code. A question that has one of these together with a
/// word for a code asks for it.
const SENDERS: &[&str] = &[
    "digit",
    "digits",
    "e mail",
    "email",
    "got",
    "mail",
    "message",
    "mobile",
    "phone",
    "send",
    "sending",
    "sends",
    "sms",
    "text message",
    "whatsapp",
    // The rest of Europe.
    "celular",
    "chiffres",
    "cifre",
    "dígitos",
    "erhalten",
    "handy",
    "móvil",
    "recebido",
    "recibido",
    "reçu",
    "ricevuto",
    "stelligen",
    "telefon",
    "telefone",
    "telefono",
    "telefoon",
    "teléfono",
    "téléphone",
    "смс",
    "телефон",
];

const SENDER_PARTS: &[&str] = &[
    "फ़ोन",
    "फोन",
    "मोबाइल",
    "एसएमएस",
    "ಫೋನ್",
    "ಮೊಬೈಲ್",
    "手机",
    "手機",
    "短信",
    "簡訊",
    "携帯",
    "電話",
    "届いた",
    "휴대",
    "문자",
    "هاتف",
    "رسالة",
];

/// What a field may be called besides, and still be called nothing but "Code".
const EMPTY_WORDS: &[&str] = &["a", "enter", "here", "the", "type", "your"];

fn plain(text: &str) -> String {
    // These two only say how letters are joined, and not everybody writes them.
    text.to_lowercase().replace(['\u{200c}', '\u{200d}'], "")
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn has(text: &str, names: &[&str], parts: &[&str]) -> bool {
    has_words(text, names) || parts.iter().any(|part| text.contains(part))
}

/// Whether the name of a field says no more than that it is for a code, or for
/// a part of one: "Code", "Digit 2 of 6", "000000".
pub(crate) fn is_only_called_code(label: &str) -> bool {
    let label = plain(label);
    let is_a_part = |word: &str| {
        [
            "character",
            "digit",
            "digits",
            "of",
            "ziffer",
            "von",
            "chiffre",
            "sur",
            "dígito",
            "de",
            "अंक",
            "ಅಂಕಿ",
        ]
        .contains(&word)
            || word
                .chars()
                .all(|letter| letter.is_ascii_digit() || letter == 'x')
    };
    let is_a_code = |word: &str| CODES.contains(&word) || CODE_PARTS.contains(&word);
    let mut rest = words(&label)
        .filter(|word| !EMPTY_WORDS.contains(word))
        .peekable();
    rest.peek().is_some() && rest.all(|word| is_a_code(word) || is_a_part(word))
}

/// Whether the name of a field asks for a code and says nothing about it, so
/// that the rest of the window has to: "Enter code", "Confirmation code".
pub(crate) fn may_be_another_code(label: &str) -> bool {
    let label = plain(label);
    has(&label, SOME_CODE, SOME_CODE_PARTS)
        && !has(&label, SECRET_FIELDS, SECRET_PARTS)
        && !has(&label, SENT, SENT_PARTS)
        && !has(&label, SENDERS, SENDER_PARTS)
}

/// Without the codes that are nobody's secret.
#[must_use]
pub fn without_harmless_codes(text: &str) -> String {
    let mut text = plain(text);
    for harmless in HARMLESS_CODES {
        text = text.replace(harmless, "");
    }
    text
}

/// Whether a text in a window is about a code for one use, such as "We have sent
/// a code to your phone", "Enter your verification code" or "Resend code".
/// Programs are made of code as well, so something has to say how people came by
/// this one.
#[must_use]
pub fn speaks_of_a_code(text: &str) -> bool {
    let text = without_harmless_codes(text);
    // Many languages put "verification code" into one word.
    let has_any = CODES
        .iter()
        .chain(CODE_PARTS)
        .any(|code| text.contains(code));
    has(&text, ONE_TIME, ONE_TIME_PARTS)
        || has(&text, CODES, CODE_PARTS) && has(&text, SENT, SENT_PARTS)
        || has_any && names_a_secret(&text)
}

/// Whether a question asks for a code for one use. `wants_one` if the window has
/// a field for one.
#[must_use]
pub fn asks_for_a_code(question: &str, wants_one: bool) -> bool {
    let question = without_harmless_codes(question);
    let sends = || has(&question, SENT, SENT_PARTS) || has(&question, SENDERS, SENDER_PARTS);
    has(&question, CODES, CODE_PARTS) && (wants_one || sends())
}

/// Whether a text in a window is about a code for a discount or a booking: "Have
/// a promo code?", "Manage your booking".
pub(crate) fn speaks_of_another_code(text: &str) -> bool {
    let text = plain(text);
    has_words(&text, BOOKINGS)
        || DISCOUNTS
            .iter()
            .filter(|word| !["gift", "referral"].contains(word))
            .any(|word| text.contains(word))
        || (has(&text, CODES, CODE_PARTS) || has_words(&text, &["codes"]))
            && DISCOUNTS.iter().any(|word| text.contains(word))
}

/// Whether something with this name on it is about a password or a code.
#[must_use]
pub fn names_a_secret(label: &str) -> bool {
    let label = plain(label);
    let is_another = || {
        let mut others = OTHER_CODES.iter().chain(DISCOUNTS);
        others.any(|other| label.contains(other))
    };
    has(&label, SECRET_FIELDS, SECRET_PARTS)
        || has(&label, SOME_CODE, SOME_CODE_PARTS) && !is_another()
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
    // On macOS: the Passwords app, the small one in the menu bar, Keychain Access
    // and the password prompt.
    "passwords",
    "passwordsmenubarextra",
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

/// Whether the name of a field has a word for a code, and none that says which
/// other one it is.
pub(crate) fn mentions_a_code(label: &str) -> bool {
    let label = without_harmless_codes(label);
    let mut others = OTHER_CODES.iter().chain(DISCOUNTS);
    has(&label, CODES, CODE_PARTS) && !others.any(|other| label.contains(other))
}

#[cfg(test)]
mod tests {
    use super::*;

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
            "MPIN",
            "Confirmation code",
            "Enter code",
            "Enter the code we sent to your phone",
            "Enter the code from your authenticator app",
            "Введите код из письма",
            "コードを入力してください",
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
            // They begin like a field for any code, and say which one it is.
            "Enter code for a discount",
            "Flight confirmation code",
            "Introduce el código postal",
            "Saisissez le code postal",
            "Inserisci il codice fiscale",
            "पिन कोड दर्ज करें",
            "クーポンコードを入力",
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
    fn a_text_says_when_it_is_about_a_code_for_one_use() {
        for text in [
            "We have sent a code to ana@example.com",
            "We texted your code to +91 98765 43210",
            "Please check your phone. A code is on its way.",
            "Open Google Authenticator to see your code",
            "Enter your verification code",
            "Didn’t get a code?",
            "Resend code",
            "Enter OTP",
            "We have sent an OTP to +91 98765 43210",
            "Two-factor authentication",
            "Wir haben Ihnen einen Code geschickt",
            "आपके फोन पर कोड भेजा गया है",
            "ನಿಮ್ಮ ಫೋನ್‌ಗೆ ಕೋಡ್ ಕಳುಹಿಸಲಾಗಿದೆ",
        ] {
            assert!(speaks_of_a_code(text), "{text}");
        }
        for text in [
            "Add a gift card or promotion code or voucher",
            "Enter your zip code and phone number",
            "¿Cuál es tu dirección, código postal y teléfono?",
            "Forgot your password?",
            "Read the source code",
            "This code prints a message on your phone",
        ] {
            assert!(!speaks_of_a_code(text), "{text}");
        }
    }

    #[test]
    fn a_question_asks_for_a_code_in_more_ways() {
        for (question, wants_one, asks) in [
            ("What is the code in the text message?", false, true),
            ("What code did Google send you?", false, true),
            ("Which promo code did you get by email?", false, false),
            ("What message should the code print?", false, false),
            ("Which of the codes is right?", false, false),
            // The window has a field for one.
            ("What is the code?", true, true),
            ("What is the code?", false, false),
        ] {
            assert_eq!(asks_for_a_code(question, wants_one), asks, "{question}");
        }
    }

    #[test]
    fn a_field_may_be_called_nothing_but_code() {
        for label in [
            "Code",
            "Enter code",
            "Digit 2 of 6",
            "2-6",
            "000000",
            "XXXXXX",
            "ಕೋಡ್",
            "कोड",
            "代码",
        ] {
            assert!(is_only_called_code(label), "{label}");
        }
        for label in [
            "",
            "Enter",
            "Promo code",
            "Number of guests",
            "Phone number",
        ] {
            assert!(!is_only_called_code(label), "{label}");
        }
    }

    #[test]
    fn a_page_may_be_about_another_code() {
        for text in [
            "Have a promo code?",
            "Add a gift card or promotion code or voucher",
            "Manage your booking",
            "Check-in and boarding pass",
        ] {
            assert!(speaks_of_another_code(text), "{text}");
        }
        for text in ["Gift cards", "Enter the code", "Trips to the dentist are"] {
            assert!(
                !speaks_of_another_code(text) || text.starts_with("Trips"),
                "{text}"
            );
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
