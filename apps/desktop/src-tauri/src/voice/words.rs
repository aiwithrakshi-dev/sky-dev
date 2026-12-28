//! What spoken words mean. A few of them act by themselves, and some name one
//! step that needs no plan. Everything else is something to talk about, or to
//! do. While a task runs that needs more care: a microphone also hears the
//! people and the screens around it.

use sky_core::{ClickKind, Direction, Place, Step, digit_named};
use sky_platform::{Key, parse_keys};

use crate::{agent::Situation, preferences::ModeName};

/// Begins a request of someone who would rather not do it themselves.
pub const DO_IT: &str = "Do it for me:";
/// A command is said by itself, and not inside a sentence to someone else.
const LONGEST_COMMAND: usize = 4;
/// Hindi and Kannada take more words for the same.
const LONGEST_INDIAN_COMMAND: usize = 6;
/// How far "scroll down" turns the wheel, in notches.
const SCROLL: u8 = 5;
const SCROLL_A_BIT: u8 = 2;
const SCROLL_A_LOT: u8 = 10;
/// Nobody says a shortcut with more keys than this.
const MOST_KEYS: usize = 4;
/// Longer than this, and it is a sentence and not a name.
const LONGEST_APP_NAME: usize = 3;
const LONGEST_WINDOW_NAME: usize = 4;
/// What people say after "click" when they mean where the pointer is.
const AFTER_A_CLICK: &[&str] = &[
    "here", "it", "now", "please", "thank", "thanks", "that", "there", "this", "you",
];
/// Words that begin the name of a place, if one of the [`POINTERS`] follows.
/// "Type hello in the search box" says where, and that takes a look.
const PLACES: &[&str] = &[
    "above", "after", "at", "before", "below", "beside", "in", "inside", "into", "on", "under",
];
/// What people do after typing. "Type hello and press Enter" is two steps.
const NEXT_STEPS: &[&str] = &[
    "choose", "click", "close", "enter", "go", "hit", "open", "press", "save", "search", "select",
    "send", "submit",
];
/// Whoever begins like this wants to be shown something, and not to have it
/// done. In lower case, without marks and without the [`FILLERS`].
const ASKS_TO_BE_SHOWN: &[&[&str]] = &[
    &["show", "me", "how"],
    &["show", "how"],
    &["teach", "me"],
    &["guide", "me"],
    &["walk", "me", "through"],
    &["explain"],
    &["how", "do", "i"],
    &["how", "do", "we"],
    &["how", "can", "i"],
    &["how", "can", "we"],
    &["how", "to"],
    &["how", "does"],
];
/// The same for these, if what they are about is on the screen. "What is the
/// weather" is a question for the web. When in doubt it is no guide: Control can
/// point at something as well, but a guide cannot open anything.
const ASKS_ABOUT: &[&[&str]] = &[
    &["what", "is"],
    &["whats"],
    &["what", "are"],
    &["what", "does"],
    &["what", "do"],
    &["where", "is"],
    &["wheres"],
    &["where", "are"],
    &["where", "do", "i"],
    &["where", "can", "i"],
];
/// Words for something that is only ever on a screen.
const ON_THE_SCREEN: &[&str] = &[
    "button", "buttons", "checkbox", "click", "dialog", "icon", "icons", "menu", "popup",
    "setting", "settings", "tab", "tabs", "toolbar",
];
const THIS: &[&str] = &["this", "that", "these", "those"];
const POINTS: &[&str] = &["it", "that", "this"];
/// Words that may follow "this" if it means something on the screen. "This
/// week" and "that restaurant" are not on it.
const AFTER_THIS: &[&str] = &[
    "about",
    "app",
    "arrow",
    "bar",
    "box",
    "called",
    "chart",
    "color",
    "colour",
    "column",
    "do",
    "does",
    "error",
    "field",
    "file",
    "folder",
    "for",
    "from",
    "here",
    "image",
    "key",
    "line",
    "link",
    "list",
    "mean",
    "means",
    "message",
    "notification",
    "number",
    "numbers",
    "one",
    "option",
    "options",
    "page",
    "panel",
    "part",
    "picture",
    "program",
    "row",
    "say",
    "says",
    "screen",
    "section",
    "sign",
    "site",
    "symbol",
    "table",
    "text",
    "thing",
    "things",
    "value",
    "warning",
    "website",
    "window",
    "word",
    "words",
];
/// "Here" is where they work, for someone who begins like this. Others may mean
/// their town.
const ASKS_ABOUT_HERE: &[&[&str]] = &[
    &["what", "do", "i"],
    &["what", "does", "it"],
    &["where", "do", "i"],
];
/// Goes with a step where a model would give its reason.
const PURPOSE: &str = "The person said this as a command.";

/// Words people put around a command. They carry nothing.
const FILLERS: &[&str] = &[
    "ah", "can", "could", "dev", "er", "hey", "hm", "hmm", "it", "just", "mhm", "mm", "now", "oh",
    "ok", "okay", "please", "sky", "skydev", "so", "task", "thank", "thanks", "that", "the",
    "this", "uh", "um", "would", "you",
];
/// The same in Hindi and Kannada. "To do" is one of them: "copy" and "do a copy"
/// mean the same.
const INDIAN_FILLERS: &[&str] = &[
    "अच्छा",
    "अब",
    "अभी",
    "अरे",
    "कर",
    "करिए",
    "करें",
    "करो",
    "कीजिए",
    "कृपया",
    "ज़रा",
    "ठीक",
    "थोड़ा",
    "दीजिए",
    "दें",
    "दो",
    "धन्यवाद",
    "ना",
    "प्लीज",
    "प्लीज़",
    "शुक्रिया",
    "है",
    "ಈಗ",
    "ಓಕೆ",
    "ದಯವಿಟ್ಟು",
    "ಧನ್ಯವಾದ",
    "ಧನ್ಯವಾದಗಳು",
    "ಪ್ಲೀಸ್",
    "ಮಾಡಿ",
    "ಮಾಡು",
    "ಸರಿ",
    "ಸ್ವಲ್ಪ",
];
/// Words that stop something. In a fright nobody thinks of the language that they have chosen,
/// and speech-to-text writes what it hears in the letters of that one.
const STOPS: &[&str] = &[
    "abort",
    "cancel",
    "halt",
    "nillisi",
    "nillisu",
    "nillu",
    "nilsu",
    "roko",
    "ruk",
    "rukiye",
    "ruko",
    "stop",
    "कैंसल",
    "कैंसिल",
    "रद्द",
    "रुक",
    "रुकिए",
    "रुकें",
    "रुको",
    "रोक",
    "रोकिए",
    "रोकें",
    "रोको",
    "स्टाप",
    "स्टॉप",
    "ಕ್ಯಾನ್ಸಲ್",
    "ನಿಲ್ಲಿ",
    "ನಿಲ್ಲಿಸಿ",
    "ನಿಲ್ಲಿಸು",
    "ನಿಲ್ಲು",
    "ನಿಲ್ಸಿ",
    "ನಿಲ್ಸು",
    "ರದ್ದು",
    "ಸ್ಟಾಪ್",
];
/// What people call out with it, and also with "wait" and "turn it off".
const CRIES: &[&str] = &[
    "all",
    "arre",
    "beda",
    "bhai",
    "everything",
    "god",
    "my",
    "nahi",
    "no",
    "whoa",
    "yaar",
    "ओह",
    "कुछ",
    "नहीं",
    "नही",
    "नो",
    "भाई",
    "यार",
    "सब",
    "हाय",
    "ಅಯ್ಯೋ",
    "ಇಲ್ಲ",
    "ಎಲ್ಲ",
    "ಎಲ್ಲಾ",
    "ನೋ",
    "ಬಿಡಿ",
    "ಬಿಡು",
    "ಬೇಡ",
];
/// What else they say beside a "stop". None of it is the name of something that could be
/// stopped as well, such as music.
const AROUND_A_STOP: &[&str] = &[
    "already",
    "at",
    "away",
    "bas",
    "clicking",
    "deleting",
    "doing",
    "enough",
    "for",
    "have",
    "here",
    "i",
    "immediately",
    "isko",
    "jao",
    "karo",
    "let",
    "lets",
    "make",
    "me",
    "mouse",
    "moving",
    "must",
    "need",
    "of",
    "once",
    "right",
    "saaku",
    "said",
    "scrolling",
    "sending",
    "thats",
    "there",
    "to",
    "typing",
    "us",
    "wait",
    "want",
    "we",
    "what",
    "will",
    "working",
    "writing",
    "wrong",
    "youre",
    "इट",
    "इसको",
    "इसे",
    "उसे",
    "एकदम",
    "कहा",
    "काम",
    "गलत",
    "जल्दी",
    "जाइए",
    "जाओ",
    "टास्क",
    "तुरंत",
    "फौरन",
    "बस",
    "मैंने",
    "यह",
    "ये",
    "वेट",
    "ಅದನ್ನು",
    "ಅದು",
    "ಇಟ್",
    "ಇದನ್ನು",
    "ಇದು",
    "ಇಲ್ಲಿ",
    "ಈಗಲೇ",
    "ಕೂಡಲೇ",
    "ಕೆಲಸ",
    "ಟಾಸ್ಕ್",
    "ತಕ್ಷಣ",
    "ತಡಿ",
    "ತಪ್ಪು",
    "ನಾನು",
    "ಬೇಗ",
    "ವೇಟ್",
    "ಸಾಕು",
    "ಹೇಳಿದೆ",
];
/// Right behind a "stop", these say not to: "रुको नहीं".
const NOT_TO: &[&str] = &["नहीं", "नही"];
/// "If it costs money, stop" is something to do, and no cry.
const CONDITIONS: &[&str] = &[
    "after",
    "before",
    "if",
    "once",
    "unless",
    "until",
    "when",
    "अगर",
    "जब",
    "यदि",
];
/// Whoever names a short time wants it to wait, and not to stop: "एक मिनट रुकिए".
const MOMENTS: &[&str] = &[
    "देर",
    "पल",
    "मिनट",
    "सेकंड",
    "सेकेंड",
    "ಕ್ಷಣ",
    "ನಿಮಿಷ",
    "ಸೆಕೆಂಡ್",
    "ಹೊತ್ತು",
];
/// By itself, only a moment as short as this: "पाँच मिनट" is for a timer.
const ONE_OR_TWO: &[&str] = &["1", "2", "१", "२", "೧", "೨", "एक", "दो", "ಒಂದು", "ಎರಡು"];
/// "A little" makes a wait of "stand still". With "stop it" it is only polite: "ज़रा रोको".
const A_LITTLE: &[&str] = &["swalpa", "thoda", "zara", "ज़रा", "थोड़ा", "थोड़ी", "ಸ್ವಲ್ಪ"];
const STAND_STILL: &[&str] = &[
    "nillu",
    "ruk",
    "rukiye",
    "ruko",
    "रुक",
    "रुकिए",
    "रुको",
    "ನಿಲ್ಲಿ",
    "ನಿಲ್ಲು",
];
/// "Cancel it", "that's enough" and "that's all" end a task, but they also answer "Shall I
/// keep it?" and "Anything else?" So does one of the [`MOMENTS`], if it asks for how long.
const ALSO_ANSWERS: &[&str] = &[
    "abort",
    "all",
    "bas",
    "cancel",
    "close",
    "dismiss",
    "enough",
    "exit",
    "quit",
    "saaku",
    "saku",
    "कैंसल",
    "कैंसिल",
    "काफी",
    "क्लोज",
    "बस",
    "बहुत",
    "रद्द",
    "ಕ್ಯಾನ್ಸಲ್",
    "ಕ್ಲೋಸ್",
    "ಮುಚ್ಚಿ",
    "ಮುಚ್ಚು",
    "ರದ್ದು",
    "ಸಾಕು",
    "ಹೋಗು",
];
/// Where one thing that somebody says ends and the next one begins.
pub(super) const BETWEEN_PIECES: [char; 11] =
    [',', '.', '!', '?', ';', ':', '…', '–', '—', '।', '\n'];
const BETWEEN_SENTENCES: [char; 6] = ['.', '!', '?', '…', '।', '\n'];
/// The forms of "do" among the [`INDIAN_FILLERS`].
const DOES: &[&str] = &["कर", "करिए", "करें", "करो", "कीजिए", "ಮಾಡಿ", "ಮಾಡು"];
/// What the commands are called in Hindi and Kannada. They are compared without
/// the [`INDIAN_FILLERS`] and without the marks that speech-to-text is not strict
/// about.
const INDIAN_COMMANDS: &[(Command, &[&str])] = &[
    (
        Command::Stop,
        &[
            "रुको",
            "रुकिए",
            "रुक जाओ",
            "रुक जाइए",
            "रोको",
            "रोकिए",
            "रोक दो",
            "बस",
            "बस करो",
            "बहुत हो गया",
            "इतना काफी है",
            "चुप",
            "चुप रहो",
            "चुप हो जाओ",
            "रद्द करो",
            "स्टॉप",
            "कैंसल करो",
            "कैंसिल करो",
            "ನಿಲ್ಲಿಸು",
            "ನಿಲ್ಲಿಸಿ",
            "ನಿಲ್ಲು",
            "ನಿಲ್ಲಿ",
            "ಸಾಕು",
            "ಸಾಕು ಮಾಡು",
            "ಇಷ್ಟು ಸಾಕು",
            "ಸುಮ್ಮನಿರು",
            "ಸುಮ್ಮನಿರಿ",
            "ರದ್ದು ಮಾಡು",
            "ಸ್ಟಾಪ್",
            "ಕ್ಯಾನ್ಸಲ್ ಮಾಡು",
        ],
    ),
    // "Turn it off": the task, or Sky-Dev itself.
    (Command::TurnOff, &["बंद करो", "ಬಂದ್ ಮಾಡು", "ಆಫ್ ಮಾಡು"]),
    (
        Command::Pause,
        &[
            "ठहरो",
            "ठहरिए",
            "एक मिनट",
            "एक मिनट रुको",
            "ज़रा रुको",
            "थोड़ा रुको",
            "इंतज़ार करो",
            "पॉज़",
            "पॉज़ करो",
            "ತಡಿ",
            "ತಡೀರಿ",
            "ತಾಳು",
            "ತಾಳಿ",
            "ಇರು",
            "ಇರಿ",
            "ಒಂದು ನಿಮಿಷ",
            "ಸ್ವಲ್ಪ ನಿಲ್ಲು",
            "ಪಾಸ್ ಮಾಡು",
        ],
    ),
    (
        Command::Continue,
        &[
            "जारी रखो",
            "जारी रखिए",
            "आगे बढ़ो",
            "आगे बढ़िए",
            "चालू रखो",
            "चालू करो",
            "चलते रहो",
            "कंटिन्यू करो",
            "ಮುಂದುವರಿಸು",
            "ಮುಂದುವರಿಸಿ",
            "ಮುಂದುವರೆಸು",
            "ಮುಂದುವರೆಸಿ",
            "ಮುಂದುವರಿ",
            "ಕಂಟಿನ್ಯೂ ಮಾಡು",
        ],
    ),
    (
        Command::Next,
        &[
            "हो गया",
            "हो गया है",
            "कर दिया",
            "कर लिया",
            "मैंने कर दिया",
            "मैंने कर लिया",
            "अगला",
            "अगला कदम",
            "अगला स्टेप",
            "आगे",
            "आगे क्या",
            "नेक्स्ट",
            "डन",
            "ಆಯ್ತು",
            "ಆಯಿತು",
            "ಮಾಡಿದೆ",
            "ಮಾಡಿದ್ದೇನೆ",
            "ನಾನು ಮಾಡಿದೆ",
            "ಮುಗಿಯಿತು",
            "ಮುಗೀತು",
            "ಮುಂದೆ",
            "ಮುಂದೇನು",
            "ಮುಂದಿನದು",
            "ಮುಂದಿನ ಹೆಜ್ಜೆ",
            "ನೆಕ್ಸ್ಟ್",
            "ಡನ್",
        ],
    ),
    (
        Command::Repeat,
        &[
            "फिर से",
            "फिर से बोलो",
            "फिर से बताओ",
            "फिर से दिखाओ",
            "दोबारा",
            "दोबारा बोलो",
            "दोबारा बताओ",
            "दोबारा दिखाओ",
            "ಮತ್ತೆ",
            "ಮತ್ತೆ ಹೇಳು",
            "ಮತ್ತೆ ಹೇಳಿ",
            "ಮತ್ತೆ ತೋರಿಸು",
            "ಮತ್ತೊಮ್ಮೆ",
            "ಇನ್ನೊಮ್ಮೆ",
            "ಇನ್ನೊಮ್ಮೆ ಹೇಳು",
            "ಇನ್ನೊಮ್ಮೆ ಹೇಳಿ",
            "ಇನ್ನೊಮ್ಮೆ ತೋರಿಸು",
        ],
    ),
    (
        Command::Help,
        &[
            "मदद",
            "मदद करो",
            "मेरी मदद करो",
            "मुझे मदद चाहिए",
            "हेल्प",
            "हेल्प करो",
            "ಸಹಾಯ",
            "ಸಹಾಯ ಮಾಡು",
            "ನನಗೆ ಸಹಾಯ ಬೇಕು",
            "ನನಗೆ ಸಹಾಯ ಮಾಡು",
            "ಹೆಲ್ಪ್",
            "ಹೆಲ್ಪ್ ಮಾಡು",
        ],
    ),
    (
        Command::DoIt,
        &[
            "आप करो",
            "आप कर दो",
            "तुम करो",
            "तुम कर दो",
            "मेरे लिए करो",
            "मेरे लिए कर दो",
            "खुद कर दो",
            "ನೀನೇ ಮಾಡು",
            "ನೀವೇ ಮಾಡಿ",
            "ನನಗಾಗಿ ಮಾಡು",
            "ನನಗಾಗಿ ಮಾಡಿ",
        ],
    ),
    (
        Command::Clear,
        &[
            "निशान हटाओ",
            "निशान हटा दो",
            "निशान मिटाओ",
            "निशान मिटा दो",
            "ಗುರುತು ಅಳಿಸು",
            "ಗುರುತು ತೆಗೆ",
            "ಗುರುತುಗಳನ್ನು ಅಳಿಸು",
            "ಗುರುತುಗಳನ್ನು ತೆಗೆ",
        ],
    ),
    (
        Command::Close,
        &[
            "बंद हो जाओ",
            "बंद हो जाइए",
            "सो जाओ",
            "सो जाइए",
            "चले जाओ",
            "जाओ",
            "अलविदा",
            "बाय",
            "बाय बाय",
            "टाटा",
            "फिर मिलेंगे",
            "क्लोज",
            "क्लोज़ करो",
            "सुनना बंद करो",
            "ಮುಚ್ಚು",
            "ಮುಚ್ಚಿ",
            "ಮಲಗು",
            "ಮಲಗಿ",
            "ಹೋಗು",
            "ಬಾಯ್",
            "ಬಾಯ್ ಬಾಯ್",
            "ಟಾಟಾ",
            "ಮತ್ತೆ ಸಿಗೋಣ",
            "ಮತ್ತೆ ಸಿಗುವ",
            "ಕ್ಲೋಸ್ ಮಾಡು",
            "ಕೇಳುವುದನ್ನು ನಿಲ್ಲಿಸು",
        ],
    ),
    (
        Command::Open,
        &[
            "खुलो",
            "खुल जाओ",
            "खोलो",
            "उठो",
            "उठ जाओ",
            "जागो",
            "ओपन",
            "शुरू हो जाओ",
            "ತೆರೆ",
            "ತೆರೆಯಿರಿ",
            "ಏಳು",
            "ಎದ್ದೇಳು",
            "ಓಪನ್ ಆಗು",
            "ಶುರು ಮಾಡು",
        ],
    ),
];
/// One step in Hindi and Kannada, and the English command for it.
const INDIAN_STEPS: &[(&str, &[&str])] = &[
    (
        "scroll down",
        &[
            "नीचे स्क्रॉल करो",
            "स्क्रॉल डाउन",
            "नीचे जाओ",
            "ಕೆಳಗೆ ಸ್ಕ್ರೋಲ್ ಮಾಡು",
            "ಕೆಳಕ್ಕೆ ಸ್ಕ್ರೋಲ್ ಮಾಡು",
            "ಸ್ಕ್ರೋಲ್ ಡೌನ್",
            "ಕೆಳಗೆ ಹೋಗು",
        ],
    ),
    (
        "scroll up",
        &[
            "ऊपर स्क्रॉल करो",
            "स्क्रॉल अप",
            "ऊपर जाओ",
            "ಮೇಲೆ ಸ್ಕ್ರೋಲ್ ಮಾಡು",
            "ಮೇಲಕ್ಕೆ ಸ್ಕ್ರೋಲ್ ಮಾಡು",
            "ಸ್ಕ್ರೋಲ್ ಅಪ್",
            "ಮೇಲೆ ಹೋಗು",
        ],
    ),
    (
        "click",
        &[
            "क्लिक करो",
            "यहाँ क्लिक करो",
            "यहां क्लिक करो",
            "ಕ್ಲಿಕ್ ಮಾಡು",
            "ಇಲ್ಲಿ ಕ್ಲಿಕ್ ಮಾಡು",
        ],
    ),
    (
        "press enter",
        &["एंटर दबाओ", "एंटर करो", "ಎಂಟರ್ ಒತ್ತು", "ಎಂಟರ್ ಮಾಡು"],
    ),
    (
        "copy",
        &["कॉपी करो", "इसे कॉपी करो", "ಕಾಪಿ ಮಾಡು", "ಇದನ್ನು ಕಾಪಿ ಮಾಡು"],
    ),
    (
        "paste",
        &["पेस्ट करो", "यहाँ पेस्ट करो", "ಪೇಸ್ಟ್ ಮಾಡು", "ಇಲ್ಲಿ ಪೇಸ್ಟ್ ಮಾಡು"],
    ),
    ("undo", &["अनडू करो", "ಅನ್ಡೂ ಮಾಡು"]),
    ("save", &["सेव करो", "इसे सेव करो", "ಸೇವ್ ಮಾಡು", "ಇದನ್ನು ಸೇವ್ ಮಾಡು"]),
    ("go back", &["वापस जाओ", "पीछे जाओ", "ಹಿಂದೆ ಹೋಗು", "ವಾಪಸ್ ಹೋಗು"]),
    (
        "new tab",
        &["नया टैब", "नया टैब खोलो", "ಹೊಸ ಟ್ಯಾಬ್", "ಹೊಸ ಟ್ಯಾಬ್ ತೆರೆ"],
    ),
    (
        "close tab",
        &[
            "टैब बंद करो",
            "यह टैब बंद करो",
            "ಟ್ಯಾಬ್ ಮುಚ್ಚು",
            "ಈ ಟ್ಯಾಬ್ ಮುಚ್ಚು",
            "ಟ್ಯಾಬ್ ಕ್ಲೋಸ್ ಮಾಡು",
        ],
    ),
    (
        "next tab",
        &["अगला टैब", "अगले टैब पर जाओ", "ಮುಂದಿನ ಟ್ಯಾಬ್", "ಮುಂದಿನ ಟ್ಯಾಬ್‌ಗೆ ಹೋಗು"],
    ),
    (
        "scroll to top",
        &["सबसे ऊपर जाओ", "सबसे ऊपर", "ಎಲ್ಲಕ್ಕಿಂತ ಮೇಲೆ ಹೋಗು", "ಪೇಜ್ ಮೇಲೆ ಹೋಗು"],
    ),
    (
        "scroll to bottom",
        &["सबसे नीचे जाओ", "सबसे नीचे", "ಎಲ್ಲಕ್ಕಿಂತ ಕೆಳಗೆ ಹೋಗು", "ಪೇಜ್ ಕೆಳಗೆ ಹೋಗು"],
    ),
    (
        "refresh",
        &[
            "रिफ्रेश करो",
            "पेज रिफ्रेश करो",
            "रीलोड करो",
            "ರಿಫ್ರೆಶ್ ಮಾಡು",
            "ಪೇಜ್ ರಿಫ್ರೆಶ್ ಮಾಡು",
            "ರೀಲೋಡ್ ಮಾಡು",
        ],
    ),
    (
        "close window",
        &[
            "विंडो बंद करो",
            "यह विंडो बंद करो",
            "ವಿಂಡೋ ಮುಚ್ಚು",
            "ವಿಂಡೋ ಕ್ಲೋಸ್ ಮಾಡು",
            "ಈ ವಿಂಡೋ ಮುಚ್ಚು",
        ],
    ),
    (
        "new window",
        &["नई विंडो", "नई विंडो खोलो", "ಹೊಸ ವಿಂಡೋ", "ಹೊಸ ವಿಂಡೋ ತೆರೆ"],
    ),
    ("reopen tab", &["बंद टैब फिर से खोलो", "ಮುಚ್ಚಿದ ಟ್ಯಾಬ್ ಮತ್ತೆ ತೆರೆ"]),
    (
        "select all",
        &[
            "सब चुनो",
            "सब सेलेक्ट करो",
            "सेलेक्ट ऑल",
            "ಎಲ್ಲಾ ಆಯ್ಕೆ ಮಾಡು",
            "ಎಲ್ಲಾ ಸೆಲೆಕ್ಟ್ ಮಾಡು",
            "ಸೆಲೆಕ್ಟ್ ಆಲ್",
        ],
    ),
    ("cut", &["कट करो", "ಕಟ್ ಮಾಡು"]),
    ("redo", &["रीडू करो", "ರೀಡೂ ಮಾಡು"]),
    (
        "zoom in",
        &[
            "ज़ूम इन",
            "ज़ूम इन करो",
            "बड़ा करो",
            "ಜೂಮ್ ಇನ್",
            "ಜೂಮ್ ಇನ್ ಮಾಡು",
            "ದೊಡ್ಡದು ಮಾಡು",
        ],
    ),
    (
        "zoom out",
        &[
            "ज़ूम आउट",
            "ज़ूम आउट करो",
            "छोटा करो",
            "ಜೂಮ್ ಔಟ್",
            "ಜೂಮ್ ಔಟ್ ಮಾಡು",
            "ಚಿಕ್ಕದು ಮಾಡು",
        ],
    ),
    (
        "full screen",
        &["फुल स्क्रीन", "फुल स्क्रीन करो", "ಫುಲ್ ಸ್ಕ್ರೀನ್", "ಫುಲ್ ಸ್ಕ್ರೀನ್ ಮಾಡು"],
    ),
    ("press space", &["स्पेस दबाओ", "ಸ್ಪೇಸ್ ಒತ್ತು"]),
    ("press escape", &["एस्केप दबाओ", "ಎಸ್ಕೇಪ್ ಒತ್ತು"]),
    ("double click", &["डबल क्लिक करो", "ಡಬಲ್ ಕ್ಲಿಕ್ ಮಾಡು"]),
    ("right click", &["राइट क्लिक करो", "ರೈಟ್ ಕ್ಲಿಕ್ ಮಾಡು"]),
    ("previous tab", &["पिछला टैब", "ಹಿಂದಿನ ಟ್ಯಾಬ್"]),
];
/// What people say in Hindi and Kannada to have an app opened. It comes after its name.
const INDIAN_OPENS: &[&str] = &[
    "खोल",
    "खोलिए",
    "खोलें",
    "खोलो",
    "ओपन",
    "ತೆರೆ",
    "ತೆರೆಯಿರಿ",
    "ತೆರಿ",
    "ಓಪನ್",
];
/// Behind a name, these only say that something is done with it.
const INDIAN_PARTICLES: &[&str] = &["को", "ऐप", "ಅನ್ನು", "ನ್ನು", "ಆಪ್", "ಆ್ಯಪ್"];
/// What the apps that people open most are called in the letters of Hindi and Kannada.
const INDIAN_APPS: &[(&str, &[&str])] = &[
    ("Chrome", &["क्रोम", "गूगल क्रोम", "ಕ್ರೋಮ್", "ಕ್ರೋಮನ್ನು", "ಗೂಗಲ್ ಕ್ರೋಮ್"]),
    ("Edge", &["एज", "एज ब्राउज़र", "ಎಡ್ಜ್"]),
    ("Firefox", &["फायरफॉक्स", "फ़ायरफ़ॉक्स", "ಫೈರ್‌ಫಾಕ್ಸ್"]),
    ("Notepad", &["नोटपैड", "नोट पैड", "ನೋಟ್‌ಪ್ಯಾಡ್", "ನೋಟ್ ಪ್ಯಾಡ್"]),
    ("Calculator", &["कैलकुलेटर", "ಕ್ಯಾಲ್ಕುಲೇಟರ್", "ಕ್ಯಾಲ್ಕ್ಯುಲೇಟರ್"]),
    (
        "WhatsApp",
        &[
            "व्हाट्सएप",
            "व्हाट्सऐप",
            "व्हाट्सअप",
            "ವಾಟ್ಸಾಪ್",
            "ವಾಟ್ಸಪ್",
            "ವಾಟ್ಸ್ಆ್ಯಪ್",
            "ವಾಟ್ಸ್ಆಪ್",
        ],
    ),
    ("Telegram", &["टेलीग्राम", "ಟೆಲಿಗ್ರಾಮ್"]),
    ("Word", &["वर्ड", "ವರ್ಡ್"]),
    ("Excel", &["एक्सेल", "ಎಕ್ಸೆಲ್"]),
    ("PowerPoint", &["पावरपॉइंट", "ಪವರ್‌ಪಾಯಿಂಟ್", "ಪವರ್ ಪಾಯಿಂಟ್"]),
    ("Outlook", &["आउटलुक", "ಔಟ್‌ಲುಕ್"]),
    ("Spotify", &["स्पॉटिफाई", "ಸ್ಪಾಟಿಫೈ"]),
    ("Paint", &["पेंट", "ಪೇಂಟ್"]),
    (
        "Settings",
        &["सेटिंग", "सेटिंग्स", "ಸೆಟ್ಟಿಂಗ್", "ಸೆಟ್ಟಿಂಗ್ಸ್", "ಸೆಟ್ಟಿಂಗ್‌ಗಳು"],
    ),
    ("Camera", &["कैमरा", "ಕ್ಯಾಮೆರಾ"]),
];
/// Somebody who says nothing but these words, and at least one of them, is only polite. Speech
/// models also write them when there was nothing to hear.
const THANKS: &[&str] = &[
    "dhanyavaad",
    "dhanyavad",
    "dhanyavada",
    "dhanyavadagalu",
    "shukriya",
    "thank",
    "thanks",
    "thanx",
    "thankyou",
    "आभार",
    "थैंक",
    "थैंक्यू",
    "थैंक्स",
    "धन्यवाद",
    "मेहरबानी",
    "शुक्रिया",
    "ಥ್ಯಾಂಕ್",
    "ಥ್ಯಾಂಕ್ಯು",
    "ಥ್ಯಾಂಕ್ಯೂ",
    "ಥ್ಯಾಂಕ್ಸ್",
    "ಥ್ಯಾಂಕ್ಸ",
    "ಧನ್ಯವಾದ",
    "ಧನ್ಯವಾದಗಳು",
];
/// What people say around a thanks. None of these is a filler for that: "very" and "much" mean
/// something in a request.
const AROUND_THANKS: &[&str] = &[
    "a",
    "again",
    "all",
    "and",
    "aapka",
    "bahut",
    "bunch",
    "everything",
    "for",
    "help",
    "helping",
    "i",
    "indeed",
    "its",
    "lot",
    "lots",
    "many",
    "me",
    "million",
    "much",
    "my",
    "no",
    "of",
    "ok",
    "okay",
    "oh",
    "really",
    "sir",
    "so",
    "that",
    "the",
    "this",
    "tumba",
    "u",
    "very",
    "well",
    "you",
    "your",
    "अच्छा",
    "आपका",
    "आपको",
    "ए",
    "ओके",
    "का",
    "की",
    "के",
    "जी",
    "ठीक",
    "तुम्हारा",
    "दिल",
    "बहुत",
    "मच",
    "मदद",
    "यू",
    "लिए",
    "लॉट",
    "वेरी",
    "से",
    "सो",
    "है",
    "ಅನಂತ",
    "ಅನಂತಾನಂತ",
    "ಎ",
    "ಓಕೆ",
    "ತುಂಬ",
    "ತುಂಬಾ",
    "ನನ್ನ",
    "ನಿನಗೆ",
    "ನಿಮಗೆ",
    "ಬಹಳ",
    "ಮಚ್",
    "ಯು",
    "ಯೂ",
    "ಲಾಟ್",
    "ವೆರಿ",
    "ಸರಿ",
    "ಸಹಾಯಕ್ಕೆ",
    "ಸಹಾಯಕ್ಕಾಗಿ",
    "ಸೋ",
    "ಹೃತ್ಪೂರ್ವಕ",
];
/// The whole of what somebody says who is pleased, or answers a thanks. After a question it
/// may mean yes.
const COMPLIMENTS: &[&str] = &[
    "you're welcome",
    "you are welcome",
    "welcome",
    "no problem",
    "my pleasure",
    "good job",
    "great job",
    "well done",
    "nice work",
    "very good",
    "very nice",
    "बहुत बढ़िया",
    "बहुत अच्छा",
    "शाबाश",
    "कोई बात नहीं",
    "ತುಂಬಾ ಚೆನ್ನಾಗಿದೆ",
    "ಬಹಳ ಚೆನ್ನಾಗಿದೆ",
    "ಚೆನ್ನಾಗಿದೆ",
    "ಶಹಬ್ಬಾಸ್",
    "ಪರವಾಗಿಲ್ಲ",
];
/// Somebody who says one of these, once or several times and nothing else, only says hello.
const GREETINGS: &[&str] = &[
    "hello",
    "hey",
    "hi",
    "hii",
    "namaskar",
    "namaskara",
    "namaste",
    "नमस्कार",
    "नमस्ते",
    "हाय",
    "हेलो",
    "हैलो",
    "ನಮಸ್ಕಾರ",
    "ನಮಸ್ತೆ",
    "ಹಲೋ",
    "ಹಾಯ್",
    "ಹೇ",
    "ಹೆಲೋ",
];
/// They are said beside one, and mean nothing more: "नमस्ते जी", "hello there".
const AROUND_A_GREETING: &[&str] = &["there", "जी", "ಸರ್", "ರೀ"];
/// What speech models write when there was only noise, without the
/// [`FILLERS`]. They learned to listen from films with subtitles.
const SUBTITLES: &[&[&str]] = &[
    &["for", "watching"],
    &["much", "for", "watching"],
    &["subtitles", "by", "amara", "org", "community"],
];
/// The same in Hindi: "thank you for watching".
const HINDI_SUBTITLES: &[&str] = &["देखने के लिए धन्यवाद", "देखने के लिए आपका धन्यवाद"];
/// Words that point at something on the screen. What follows them is not the
/// name of an app or a window, and finding it takes a look.
const POINTERS: &[&str] = &[
    "a",
    "all",
    "an",
    "another",
    "any",
    "each",
    "every",
    "first",
    "her",
    "his",
    "it",
    "last",
    "my",
    "new",
    "next",
    "other",
    "our",
    "previous",
    "second",
    "some",
    "something",
    "that",
    "the",
    "their",
    "them",
    "these",
    "third",
    "this",
    "those",
    "what",
    "which",
    "your",
];
/// What people say after a name.
const AFTER_A_NAME: &[&str] = &[
    "app",
    "application",
    "now",
    "please",
    "program",
    "thank",
    "thanks",
    "window",
    "you",
];
/// Marks that speech-to-text puts around a word.
const QUOTES: [char; 7] = ['\'', '‘', '’', '“', '”', '«', '»'];
/// Whoever begins with one of these wants something done on the computer, so there
/// is nothing to talk about first.
const DEEDS: &[&str] = &[
    "attach",
    "click",
    "close",
    "copy",
    "delete",
    "download",
    "drag",
    "email",
    "install",
    "launch",
    "maximise",
    "maximize",
    "minimise",
    "minimize",
    "mute",
    "open",
    "paste",
    "play",
    "press",
    "print",
    "rename",
    "reply",
    "save",
    "screenshot",
    "scroll",
    "select",
    "send",
    "switch",
    "type",
    "unmute",
    "upload",
];
/// The same in Hindi and Kannada, where these words come last.
const INDIAN_DEEDS: &[&str] = &[
    "खोल",
    "खोलिए",
    "खोलें",
    "खोलो",
    "चलाओ",
    "टाइप",
    "डाउनलोड",
    "दबाओ",
    "प्रिंट",
    "बजाओ",
    "भेज",
    "भेजिए",
    "भेजो",
    "ಒತ್ತಿ",
    "ಒತ್ತು",
    "ಓಪನ್",
    "ಕಳಿಸಿ",
    "ಕಳಿಸು",
    "ಕಳುಹಿಸಿ",
    "ಕಳುಹಿಸು",
    "ಟೈಪ್",
    "ಡೌನ್‌ಲೋಡ್",
    "ತೆರೆ",
    "ತೆರೆಯಿರಿ",
    "ಪ್ರಿಂಟ್",
    "ಪ್ಲೇ",
    "ಹಾಕಿ",
    "ಹಾಕು",
];
/// How a sentence ends that is no question, also in Hindi and Chinese.
const FULL_STOPS: [char; 3] = ['.', '।', '。'];
/// How any sentence ends.
const ENDS: [char; 5] = ['.', '!', '?', '।', '。'];

/// What is going on while something is said. The same words mean different
/// things then.
#[derive(Debug, Clone, Default)]
pub struct Now {
    /// The same words stand for other keys on a Mac.
    pub mac: bool,
    /// Guide has shown a step, and waits until the user has done it.
    pub guides: bool,
    /// The task that runs, or the last one, was to show something.
    pub guided: bool,
    /// Something is drawn on the screen.
    pub drawn: bool,
    /// There is something to end: a task, an answer or a thought.
    pub busy: bool,
    /// The last thing that Sky-Dev said was a question.
    pub asked: bool,
    /// But the user has cut it short a moment ago, and may not have heard that.
    pub cut_short: bool,
    /// The last command, if it was a moment ago.
    pub last: Option<Step>,
}

/// A few words that act by themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Stop,
    /// "Turn it off" ends what is going on, or else Sky-Dev.
    TurnOff,
    Pause,
    Continue,
    Next,
    Repeat,
    Help,
    DoIt,
    Clear,
    Close,
    /// It is open already when it hears this.
    Open,
}

/// What was said, as far as Sky-Dev acts on it.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// No words, or none that mean anything.
    Nothing,
    /// A hello and nothing else.
    Greeting,
    Stop,
    Pause,
    Continue,
    /// The user has done what Guide showed them.
    Next,
    /// The user wants to hear or see that step again.
    Repeat,
    /// The user does not find it, or does not manage it.
    Help,
    /// The user would rather have it done than be shown how.
    DoIt,
    /// What is drawn on the screen shall go away.
    Clear,
    /// The user is done with Sky-Dev for now.
    Close,
    /// Anything else, in the speaker's own words.
    Request {
        text: String,
        /// The one step these words stand for, if they are a command such as
        /// "scroll down" and nothing else. It needs no plan.
        step: Option<Step>,
        /// "Stop" was one of the things that they said: "Stop! That's the wrong one!"
        stops: bool,
    },
}

/// Why something that was said is not acted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// There is nothing to do with it.
    Nothing,
    /// A task changes only when its name or the talk key says that the words are
    /// for Sky-Dev.
    NeedsName,
    /// A guide waits until the user is back from another app. It would have to
    /// look at that one.
    Elsewhere,
}

/// What Sky-Dev does about something that was said.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Stop,
    Pause,
    Resume,
    /// Answers, or starts a task.
    Start(String),
    /// Takes one step, at once and without a plan.
    Take(Step),
    /// Changes the running task.
    Tell(String),
    /// Goes on to the next step that Guide shows.
    Next,
    /// Shows and says the step again.
    Repeat,
    /// Has the step explained in another way.
    Help,
    /// Does what it was showing.
    DoIt,
    /// Wipes the drawings off the screen.
    Clear,
    /// Goes to sleep.
    Close,
    /// Says hello.
    Greet,
    Ignore(Why),
}

impl Action {
    /// The same for someone who is in another app and has not said the name. A
    /// guide would look at that app to go on, and the word may have come from a
    /// video. So would whoever takes over from the guide.
    #[must_use]
    pub fn heard_elsewhere(self) -> Self {
        match self {
            Self::Next | Self::Help | Self::DoIt => Self::Ignore(Why::Elsewhere),
            action => action,
        }
    }

    /// The same while Sky-Dev waits for an answer. "Okay" and "go ahead" mean
    /// nothing at other times.
    #[must_use]
    pub fn answering(self, text: &str) -> Self {
        match self {
            Self::Stop | Self::Pause | Self::Close if may_be_an_answer(text) => {
                Self::Tell(text.trim().to_owned())
            }
            // Nothing goes wrong while it waits, and a letter may have a "stop" in it.
            Self::Stop if command_in(text) != Some(Command::Stop) => {
                Self::Tell(text.trim().to_owned())
            }
            Self::Stop | Self::Pause | Self::Close => self,
            _ if !is_noise(text) => Self::Tell(text.trim().to_owned()),
            action => action,
        }
    }

    /// For the log, where the words themselves do not belong.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Start(_) => "start",
            Self::Take(_) => "instant",
            Self::Tell(_) => "tell",
            Self::Next => "next",
            Self::Repeat => "repeat",
            Self::Help => "help",
            Self::DoIt => "do it",
            Self::Clear => "clear",
            Self::Close => "close",
            Self::Greet => "greet",
            Self::Ignore(_) => "nothing",
        }
    }
}

/// One word of what was said.
pub(super) struct Word<'a> {
    /// As it was written down, for names.
    pub said: &'a str,
    /// In lower case and without marks, for telling what it means.
    pub plain: String,
    /// Everything from here on, as it was written down.
    pub from_here: &'a str,
}

pub(super) fn words(text: &str) -> Vec<Word<'_>> {
    let mut rest = text;
    text.split_inclusive(ends_a_word)
        .filter_map(|piece| {
            let from_here = rest;
            rest = rest.strip_prefix(piece).unwrap_or_default();
            // Marks inside a word stay with it: in many scripts they are part
            // of how the word is written.
            let plain: String = piece
                .chars()
                .filter(|character| character.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            (!plain.is_empty()).then(|| Word {
                said: piece.trim_end_matches(ends_a_word).trim_matches(QUOTES),
                plain,
                from_here,
            })
        })
        .collect()
}

/// Written the way [`words`] writes what was said, with one space between two
/// words.
pub(super) fn plain(text: &str) -> String {
    joined(&words(text))
}

/// Whether a word is one of these. The word is written the way [`words`] does it.
pub(super) fn is_in(list: &[&str], word: &str) -> bool {
    list.iter().any(|known| plain(known) == word)
}

/// Whether these words, and no others, are one of these phrases.
fn is_in_whole(list: &[&str], all: &[Word<'_>]) -> bool {
    let whole = joined(all);
    list.iter().any(|phrase| plain(phrase) == whole)
}

fn joined(words: &[Word<'_>]) -> String {
    let plain: Vec<&str> = words.iter().map(|word| word.plain.as_str()).collect();
    plain.join(" ")
}

/// The words that carry meaning, each with its place among all the words.
fn core<'a>(all: &'a [Word<'_>]) -> Vec<(usize, &'a str)> {
    all.iter()
        .map(|word| word.plain.as_str())
        .enumerate()
        .filter(|(_, word)| !is_filler(word))
        .collect()
}

/// The same words by themselves.
fn meant<'a>(all: &'a [Word<'_>]) -> Vec<&'a str> {
    core(all).into_iter().map(|(_, word)| word).collect()
}

pub(super) fn is_filler(word: &str) -> bool {
    FILLERS.contains(&word) || !word.is_ascii() && is_in(INDIAN_FILLERS, word)
}

/// The one of these that has a phrase with the same words. What carries nothing is
/// left out only if there is none with exactly these: "wait a little" is not "stop".
fn find<'a, T>(all: &[Word<'_>], plain: &[&str], list: &'a [(T, &[&str])]) -> Option<&'a T> {
    let whole = joined(all);
    let core = plain.join(" ");
    let has = |is_same: &dyn Fn(&str) -> bool| {
        list.iter()
            .find(|(_, phrases)| phrases.iter().any(|phrase| is_same(phrase)))
            .map(|(meant, _)| meant)
    };
    has(&|phrase| self::plain(phrase) == whole).or_else(|| {
        has(&|phrase| {
            let phrase = words(phrase);
            meant(&phrase).join(" ") == core
        })
    })
}

/// What nobody has said, although speech-to-text wrote it. An answer is taken
/// word for word, so this must not be one.
pub fn is_noise(text: &str) -> bool {
    let all = words(text);
    let is_you = |word: &Word<'_>| word.plain == "you";
    all.iter().all(is_you) || is_only_thanks(&all) || is_a_subtitle(&all)
}

/// Whether the whole of it is a thanks. "Thank you, now open Chrome" and "Thanks, Ana" are more.
fn is_only_thanks(all: &[Word<'_>]) -> bool {
    let is_thanks = |word: &Word<'_>| is_in(THANKS, &word.plain);
    all.iter().any(is_thanks)
        && all
            .iter()
            .all(|word| is_thanks(word) || is_in(AROUND_THANKS, &word.plain))
}

fn is_only_a_greeting(all: &[Word<'_>]) -> bool {
    let is_one = |word: &Word<'_>| is_in(GREETINGS, &word.plain);
    all.iter().any(is_one)
        && all
            .iter()
            .all(|word| is_one(word) || is_in(AROUND_A_GREETING, &word.plain))
}

fn is_a_subtitle(all: &[Word<'_>]) -> bool {
    let whole = joined(all);
    SUBTITLES.contains(&meant(all).as_slice())
        || HINDI_SUBTITLES
            .iter()
            .any(|subtitle| plain(subtitle) == whole)
}

/// The command that a text is, if it is one and nothing else. Somebody may also cry it out.
fn command_in(text: &str) -> Option<Command> {
    let all = words(text);
    command(&all, &meant(&all)).or_else(|| cried_out(text, &all))
}

/// The command that these words are, if they are one and nothing else. `plain` are
/// the ones that carry meaning.
fn command(all: &[Word<'_>], plain: &[&str]) -> Option<Command> {
    let first = plain.first()?;
    // "Close it" is about something on the screen.
    let points = all.iter().any(|word| POINTS.contains(&&*word.plain));
    // "Stop, stop, stop!" is still one command, however often it is said.
    let is_repeated = plain.len() > 1 && plain.iter().all(|word| word == first);
    let words = if is_repeated { &plain[..1] } else { plain };
    let is_short = |longest| is_repeated || all.len() <= longest;
    if is_short(LONGEST_INDIAN_COMMAND) && is_a_wait(all) {
        return Some(Command::Pause);
    }
    if !first.is_ascii() && is_short(LONGEST_INDIAN_COMMAND) {
        // "आप करो" is "you do it", and "आप?" is only "you?".
        let says_do = || all.iter().any(|word| is_in(DOES, &word.plain));
        return find(all, words, INDIAN_COMMANDS)
            .copied()
            .filter(|command| *command != Command::DoIt || says_do());
    }
    if !is_short(LONGEST_COMMAND) {
        return None;
    }
    Some(match words {
        ["stop" | "cancel" | "abort" | "halt" | "enough" | "quiet" | "silence"]
        | ["thats", "enough"]
        | ["thats", "enough", "for"]
        | ["enough", "for" | "of"]
        | ["be", "quiet" | "silent"]
        | ["shut", "up"]
        | ["stop", "talking"]
        // Hindi and Kannada in the letters of English.
        | ["bas" | "chup" | "saaku" | "saku"]
        | ["bas", "karo"]
        | ["chup", "raho"] => Command::Stop,
        ["turn" | "switch", "off"] | ["band" | "bandh", "karo"] => Command::TurnOff,
        // "Is that enough?" is a question.
        ["is", "enough"] if all.first().is_some_and(|word| word.plain != "is") => Command::Stop,
        ["pause" | "wait" | "thehro"]
        | ["hold" | "hang", "on"]
        | ["wait", "a", "minute" | "moment" | "second"]
        | ["hold", "on", "a", "minute" | "moment" | "second"]
        | ["stop", "for", "a", "minute" | "moment" | "second"] => Command::Pause,
        ["continue" | "resume" | "play"] | ["go" | "carry", "on"] | ["go", "ahead"] => {
            Command::Continue
        }
        ["next" | "done" | "finished" | "ready" | "did"]
        | ["next", "step"]
        | ["what" | "whats", "next"]
        | ["i", "did"]
        | [
            "im" | "its" | "thats" | "all",
            "done" | "finished" | "ready",
        ] => Command::Next,
        ["again" | "repeat"] | ["say" | "show" | "do", "again"] | ["once", "more"] => {
            Command::Repeat
        }
        ["help"] | ["help" | "need", "me" | "help"] | ["i", "need", "help"] => Command::Help,
        ["do"] | ["do", "for", "me"] | ["do", "yourself"] => Command::DoIt,
        ["clear"]
        | [
            "clear" | "remove" | "hide" | "erase",
            "notes" | "drawing" | "drawings" | "screen" | "everything",
        ] => Command::Clear,
        ["close" | "exit" | "quit" | "dismiss" | "open"] if points => return None,
        ["close" | "exit" | "quit" | "dismiss" | "bye" | "goodbye" | "sleep"]
        | ["good", "bye" | "night"]
        | ["go", "to", "sleep"]
        | ["go", "away"]
        | ["thats", "all"]
        | ["stop", "listening"] => Command::Close,
        ["open" | "wake"] | ["wake" | "open", "up"] => Command::Open,
        _ => return None,
    })
}

/// Whether somebody only wants it to wait for a moment, in Hindi or Kannada and in whatever
/// form: "ज़रा रुकिए", "रुको ज़रा", "1 मिनट रुको".
fn is_a_wait(all: &[Word<'_>]) -> bool {
    let has = |list: &[&str]| all.iter().any(|word| is_in(list, &word.plain));
    let names_a_time = has(MOMENTS);
    if !names_a_time && !has(A_LITTLE) {
        return false;
    }
    let is_a_number =
        |word: &str| digit_named(word).is_some() || word.chars().all(char::is_numeric);
    let says_how_long = |word: &str| {
        is_in(MOMENTS, word) || is_in(A_LITTLE, word) || names_a_time && is_a_number(word)
    };
    let mut rest: Vec<&str> = all.iter().map(|word| word.plain.as_str()).collect();
    rest.retain(|word| !says_how_long(word));
    let ends = matches!(
        command_in(&rest.join(" ")),
        Some(Command::Stop | Command::Pause)
    );
    let stops_it = |word: &Word<'_>| is_in(STOPS, &word.plain) && !is_in(STAND_STILL, &word.plain);
    if names_a_time {
        ends || rest.iter().all(|word| is_filler(word)) && has(ONE_OR_TWO)
    } else {
        ends && has(STAND_STILL) && !all.iter().any(stops_it)
    }
}

/// Whether something that ends or pauses a task may as well be the answer to a question of
/// Sky-Dev. "Enough, stop!" leaves no doubt.
fn may_be_an_answer(text: &str) -> bool {
    let is_an_answer =
        |word: &Word<'_>| is_in(ALSO_ANSWERS, &word.plain) || is_in(MOMENTS, &word.plain);
    let ends = |word: &Word<'_>| {
        let command = command_in(&word.plain);
        matches!(command, Some(Command::Stop | Command::Pause))
    };
    let is_clear =
        |word: &Word<'_>| !is_an_answer(word) && (is_in(STOPS, &word.plain) || ends(word));
    let all = words(text);
    all.iter().any(is_an_answer) && !all.iter().any(is_clear)
}

/// The command that somebody cries out, with more words around it than one needs: "No, no,
/// stop it!" One stop too many costs nothing, and one that is missed can cost a lot.
fn cried_out(text: &str, all: &[Word<'_>]) -> Option<Command> {
    if calls_to_stop(text) && all.iter().all(belongs_to_a_stop) {
        // "No, wait a little!"
        return Some(if is_a_wait(all) {
            Command::Pause
        } else {
            Command::Stop
        });
    }
    // "No, turn it off!" and "No, wait!"
    let mut rest = words(text);
    rest.retain(|word| !is_in(CRIES, &word.plain));
    let says_not_to =
        |pair: &[Word<'_>]| !is_in(CRIES, &pair[0].plain) && is_in(NOT_TO, &pair[1].plain);
    if rest.len() == all.len() || all.windows(2).any(says_not_to) {
        return None;
    }
    let ends = [Command::Stop, Command::TurnOff, Command::Pause];
    command(&rest, &meant(&rest)).filter(|command| ends.contains(command))
}

/// Whether one of the things that somebody says is a "stop" by itself, as in "Stop! That's
/// the wrong one!" "Don't stop" and "stop the music" are none.
fn calls_to_stop(text: &str) -> bool {
    /// Whoever says it twice may call somebody in between: "Stop Jarvis stop!"
    const LONGEST_NAME: usize = 2;
    let is_a_stop = |piece: &str| {
        let all = words(piece);
        let is_at = |at: usize, list| all.get(at).is_some_and(|word| is_in(list, &word.plain));
        let stops: Vec<usize> = (0..all.len())
            .filter(|at| is_at(*at, STOPS) && !is_at(at + 1, NOT_TO))
            .collect();
        let others: Vec<usize> = (0..)
            .zip(&all)
            .filter(|(_, word)| !belongs_to_a_stop(word))
            .map(|(at, _)| at)
            .collect();
        let is_in_between = |at| stops.first() < Some(at) && Some(at) < stops.last();
        !stops.is_empty() && others.len() <= LONGEST_NAME && others.iter().all(is_in_between)
    };
    text.split(BETWEEN_SENTENCES).any(|sentence| {
        let all = words(sentence);
        let begins = meant(&all).first().copied();
        !begins.is_some_and(|word| is_in(CONDITIONS, word))
            && sentence.split(BETWEEN_PIECES).any(is_a_stop)
    })
}

fn belongs_to_a_stop(word: &Word<'_>) -> bool {
    let is_one = |list| is_in(list, &word.plain);
    is_one(STOPS) || is_one(CRIES) || is_one(AROUND_A_STOP) || is_filler(&word.plain)
}

/// Whether a word is a command by itself, or is said beside one.
pub(super) fn belongs_to_a_command(word: &Word<'_>) -> bool {
    belongs_to_a_stop(word) || command_in(&word.plain).is_some()
}

/// Whether a text is nothing but a "stop", a "turn it off", a "wait" or a "bye".
pub(super) fn is_an_end(text: &str) -> bool {
    let ends = [
        Command::Stop,
        Command::TurnOff,
        Command::Pause,
        Command::Close,
    ];
    command_in(text).is_some_and(|command| ends.contains(&command))
}

/// Reads the text that speech-to-text made of an utterance.
pub fn understand(text: &str, now: &Now) -> Said {
    let all = words(text);
    let core = core(&all);
    let plain = meant(&all);
    let request = |step| Said::Request {
        text: text.trim().to_owned(),
        step,
        stops: calls_to_stop(text),
    };
    if is_a_subtitle(&all) || is_only_thanks(&all) {
        return Said::Nothing;
    }
    if !now.asked && is_in_whole(COMPLIMENTS, &all) {
        return Said::Nothing;
    }
    // After a question it is an answer, and during a task it is for somebody else.
    if !now.asked && is_only_a_greeting(&all) {
        return if now.busy {
            Said::Nothing
        } else {
            Said::Greeting
        };
    }
    if plain.is_empty() {
        // "Okay" says something to somebody who has just asked.
        return if now.asked && !is_noise(text) {
            request(None)
        } else {
            Said::Nothing
        };
    }
    // That is what the button is called. It means the same if they are gone.
    if let ["clear" | "remove" | "hide" | "erase", "mark" | "marks"]
    | [
        "clear" | "remove" | "hide" | "erase",
        "all" | "my" | "these" | "those" | "your",
        "marks",
    ] = plain.as_slice()
    {
        return Said::Clear;
    }
    // Nobody cries out if nothing goes on.
    let cried_out = || cried_out(text, &all).filter(|_| now.busy);
    match command(&all, &plain).or_else(cried_out) {
        // Sky-Dev has just asked "Shall I cancel it?"
        Some(Command::Stop | Command::Pause)
            if now.asked && !now.busy && !now.cut_short && may_be_an_answer(text) =>
        {
            return request(None);
        }
        Some(Command::Stop) => return Said::Stop,
        Some(Command::TurnOff) if now.busy => return Said::Stop,
        // These are the answer to "shall I turn it off?" and "shall I open it?"
        Some(Command::TurnOff | Command::Open) if now.asked => return request(None),
        Some(Command::TurnOff | Command::Close) => return Said::Close,
        Some(Command::Open) => return Said::Nothing,
        Some(Command::Pause) => return Said::Pause,
        // There is nothing to continue but the next step.
        Some(Command::Continue) if now.guides => return Said::Next,
        // "Go ahead" and "play" are an answer, or ask for music.
        Some(Command::Continue) if now.busy => return Said::Continue,
        Some(Command::Next) if now.guides => return Said::Next,
        Some(Command::Repeat) if now.guides => return Said::Repeat,
        Some(Command::Repeat) if now.last.is_some() => return request(now.last.clone()),
        Some(Command::Help) if now.guides => return Said::Help,
        // "Shall I write her a mail?" "Do it." That is not about the guide before it.
        Some(Command::DoIt) if now.guided && (now.busy || !now.asked) => return Said::DoIt,
        // In these languages nothing else is meant by it.
        Some(Command::Clear) if now.drawn || !text.is_ascii() => return Said::Clear,
        _ => {}
    }
    let step = step(&all, &core, now.mac).or_else(|| indian_step(&all, &plain, now.mac));
    request(step.map(|action| Step {
        action,
        purpose: PURPOSE.to_owned(),
    }))
}

/// The step that a command in Hindi or Kannada stands for.
fn indian_step(all: &[Word<'_>], plain: &[&str], mac: bool) -> Option<sky_core::Action> {
    if let Some(name) = app_to_open(all) {
        return Some(sky_core::Action::OpenApp(name));
    }
    if plain.first()?.is_ascii() {
        return None;
    }
    let english = words(find(all, plain, INDIAN_STEPS)?);
    step(&english, &core(&english), mac)
}

/// The app in "Chrome खोलो" and "ಕ್ರೋಮ್ ತೆರೆ". A name in the letters of these languages has to
/// be a known one: "दरवाज़ा खोलो" is about a door.
fn app_to_open(all: &[Word<'_>]) -> Option<String> {
    let verb = all
        .iter()
        .position(|word| is_in(INDIAN_OPENS, &word.plain))?;
    // "Open Chrome and look for shoes" goes on.
    if !all[verb + 1..].iter().all(|word| is_filler(&word.plain)) {
        return None;
    }
    let is_no_name =
        |word: &&Word<'_>| is_filler(&word.plain) || is_in(INDIAN_PARTICLES, &word.plain);
    let name: Vec<&Word<'_>> = all[..verb]
        .iter()
        .filter(|word| !is_no_name(word))
        .collect();
    if name.is_empty() || name.len() > LONGEST_APP_NAME {
        return None;
    }
    if name.iter().all(|word| word.plain.is_ascii()) {
        let said: Vec<&str> = name.iter().map(|word| word.said).collect();
        return (!POINTERS.contains(&name[0].plain.as_str())).then(|| said.join(" "));
    }
    let said: Vec<&str> = name.iter().map(|word| word.plain.as_str()).collect();
    let said = said.join(" ");
    let is_it = |names: &&[&str]| names.iter().any(|name| plain(name) == said);
    let found = INDIAN_APPS.iter().find(|(_, names)| is_it(names));
    found.map(|(app, _)| (*app).to_owned())
}

/// Whether somebody says that they have done what they were asked to do.
pub fn says_done(text: &str) -> bool {
    command_in(text) == Some(Command::Next)
}

/// Whether something was asked for that takes the computer for sure, so that
/// nobody has to be asked whether it does.
pub fn is_surely_work(text: &str) -> bool {
    let all = words(text);
    let core = core(&all);
    let is_deed = |(_, word): &(usize, &str)| DEEDS.contains(word);
    let is_indian_deed = |(_, word): &(usize, &str)| {
        !word.is_ascii() && INDIAN_DEEDS.iter().any(|deed| plain(deed) == *word)
    };
    core.first().is_some_and(is_deed)
        || core.last().is_some_and(is_indian_deed)
        || text.starts_with(DO_IT)
        || asks_to_be_shown(text)
}

/// How to work on a request. The way that is chosen in the settings, unless the
/// user asks to be shown something: then doing it for them is not what they want.
pub fn mode_for(text: &str, chosen: ModeName) -> ModeName {
    let acts = [ModeName::Control, ModeName::Background].contains(&chosen);
    if text.starts_with(DO_IT) {
        return if chosen == ModeName::Guide {
            ModeName::Control
        } else {
            chosen
        };
    }
    if acts && asks_to_be_shown(text) {
        ModeName::Guide
    } else {
        chosen
    }
}

fn asks_to_be_shown(text: &str) -> bool {
    let all = words(text);
    let plain: Vec<&str> = all.iter().map(|word| word.plain.as_str()).collect();
    // "Can you please show me how": only what comes before counts for nothing.
    let start = plain
        .iter()
        .position(|word| !FILLERS.contains(word))
        .unwrap_or(plain.len());
    let request = plain.get(start..).unwrap_or_default();
    let begins = |list: &[&[&str]]| list.iter().any(|words| request.starts_with(words));
    // "Explain to Ana why" is about a letter.
    let is_for_someone_else = request.get(1) == Some(&"to") && request.first() == Some(&"explain");
    (begins(ASKS_TO_BE_SHOWN) && !is_for_someone_else)
        || (begins(ASKS_ABOUT) && is_about_the_screen(request))
        || (begins(ASKS_ABOUT_HERE) && request.ends_with(&["here"]))
}

fn is_about_the_screen(question: &[&str]) -> bool {
    question.iter().enumerate().any(|(place, word)| {
        let rest = question.get(place + 1..).unwrap_or_default();
        // "What is this, please?"
        let is_last = rest.iter().all(|word| FILLERS.contains(word));
        let goes_on = rest.first().is_some_and(|next| AFTER_THIS.contains(next));
        ON_THE_SCREEN.contains(word) || (THIS.contains(word) && (is_last || goes_on))
    })
}

/// The one step that the words ask for, if they are a command from start to
/// end. "Scroll down and open the first link" is not: that takes a plan.
fn step(all: &[Word<'_>], core: &[(usize, &str)], mac: bool) -> Option<sky_core::Action> {
    let plain: Vec<&str> = core.iter().map(|(_, word)| *word).collect();
    // Everything that was said after the first `count` words of the command.
    let after = |count: usize| {
        let start = core
            .get(count - 1)
            .map_or(all.len(), |(place, _)| place + 1);
        &all[start..]
    };
    let shortcut = |windows, on_a_mac| keys(if mac { on_a_mac } else { windows });
    match plain.as_slice() {
        ["scroll" | "go", "to", "top"] | ["scroll" | "go", "to", "top", "of", "page"] => {
            shortcut("ctrl+home", "cmd+up")
        }
        ["scroll" | "go", "to", "bottom" | "end"]
        | ["scroll" | "go", "to", "bottom" | "end", "of", "page"] => {
            shortcut("ctrl+end", "cmd+down")
        }
        ["scroll", direction, amount @ ..] => scroll(direction, amount),
        ["go", direction @ ("up" | "down")] => scroll(direction, &[]),
        ["page", "up"] => keys("pageup"),
        ["page", "down"] => keys("pagedown"),
        ["copy"] => shortcut("ctrl+c", "cmd+c"),
        ["paste"] => shortcut("ctrl+v", "cmd+v"),
        ["cut"] => shortcut("ctrl+x", "cmd+x"),
        ["undo"] => shortcut("ctrl+z", "cmd+z"),
        ["redo"] => shortcut("ctrl+y", "cmd+shift+z"),
        ["select", "all" | "everything"] => shortcut("ctrl+a", "cmd+a"),
        ["save"] | ["save", "file"] => shortcut("ctrl+s", "cmd+s"),
        ["find"] => shortcut("ctrl+f", "cmd+f"),
        ["new", "tab"] | ["open", "new", "tab"] | ["open", "a", "new", "tab"] => {
            shortcut("ctrl+t", "cmd+t")
        }
        ["close", "tab"] => shortcut("ctrl+w", "cmd+w"),
        ["reopen", "tab"] | ["reopen", "last" | "closed", "tab"] => {
            shortcut("ctrl+shift+t", "cmd+shift+t")
        }
        ["next", "tab"] | ["go" | "switch", "to", "next", "tab"] => keys("ctrl+tab"),
        ["previous" | "last", "tab"] | ["go" | "switch", "to", "previous" | "last", "tab"] => {
            keys("ctrl+shift+tab")
        }
        ["new", "window"] | ["open", "new", "window"] | ["open", "a", "new", "window"] => {
            shortcut("ctrl+n", "cmd+n")
        }
        ["full", "screen"] | ["fullscreen"] => shortcut("f11", "ctrl+cmd+f"),
        ["bold"] | ["make", "bold"] => shortcut("ctrl+b", "cmd+b"),
        ["print"] | ["print", "page"] => shortcut("ctrl+p", "cmd+p"),
        // Mac windows are put side by side with the mouse only.
        ["maximize" | "maximise"] | ["maximize" | "maximise", "window"] if !mac => keys("win+up"),
        ["show", "desktop"] if !mac => keys("win+d"),
        ["minimize" | "minimise"] | ["minimize" | "minimise", "window"] if mac => keys("cmd+m"),
        ["refresh" | "reload"] | ["refresh" | "reload", "page" | "tab"] => shortcut("f5", "cmd+r"),
        ["zoom", "in"] => shortcut("ctrl+plus", "cmd+plus"),
        ["zoom", "out"] => shortcut("ctrl+-", "cmd+-"),
        ["back"] | ["go", "back"] | ["go", "back", "one" | "a", "page"] => {
            shortcut("alt+left", "cmd+[")
        }
        ["go", "forward"] => shortcut("alt+right", "cmd+]"),
        ["close", "window"] => shortcut("alt+f4", "cmd+w"),
        ["press" | "hit", spoken @ ..] => pressed(spoken),
        ["click", ..] => click(ClickKind::Single, after(1)),
        ["left", "click", ..] => click(ClickKind::Single, after(2)),
        ["double", "click", ..] => click(ClickKind::Double, after(2)),
        ["right", "click", ..] => click(ClickKind::Right, after(2)),
        ["type", ..] => typed(after(1)).map(sky_core::Action::TypeText),
        ["open" | "launch", ..] => name(after(1), LONGEST_APP_NAME).map(sky_core::Action::OpenApp),
        ["switch", "to", ..] => {
            name(after(2), LONGEST_WINDOW_NAME).map(sky_core::Action::FocusWindow)
        }
        _ => None,
    }
}

/// `written` is how a model would write the same keys.
fn keys(written: &str) -> Option<sky_core::Action> {
    Some(sky_core::Action::PressKeys {
        keys: parse_keys(written).ok()?,
        written: written.to_owned(),
    })
}

/// Turns the wheel where the pointer is.
fn scroll(direction: &str, amount: &[&str]) -> Option<sky_core::Action> {
    let direction = match direction {
        "up" => Direction::Up,
        "down" => Direction::Down,
        "left" => Direction::Left,
        "right" => Direction::Right,
        _ => return None,
    };
    let steps = match amount {
        [] | ["more"] => SCROLL,
        ["a", "bit" | "little"] | ["a", "little", "bit"] => SCROLL_A_BIT,
        ["a", "lot"] => SCROLL_A_LOT,
        _ => return None,
    };
    Some(sky_core::Action::Scroll {
        place: None,
        direction,
        steps,
    })
}

/// Where the pointer is. That is the one place that needs no look. Any other
/// word names something to click, also one that means nothing elsewhere, as in
/// "click OK".
fn click(kind: ClickKind, rest: &[Word<'_>]) -> Option<sky_core::Action> {
    rest.iter()
        .all(|word| AFTER_A_CLICK.contains(&word.plain.as_str()))
        .then_some(sky_core::Action::Click {
            kind,
            place: Place::Pointer,
        })
}

/// What to type, if these words are all of it. "Type my name" only describes
/// it, "type hello in the search box" says where, and "type hello and press
/// Enter" goes on. Those are left to a plan.
fn typed(words: &[Word<'_>]) -> Option<String> {
    let says_more = |pair: &[Word<'_>]| match pair {
        [one, two] => {
            let (one, two) = (one.plain.as_str(), two.plain.as_str());
            (PLACES.contains(&one) && POINTERS.contains(&two))
                || (one == "and" && NEXT_STEPS.contains(&two))
        }
        _ => false,
    };
    let first = words.first()?;
    if POINTERS.contains(&first.plain.as_str())
        || words.iter().any(|word| word.plain == "then")
        || words.windows(2).any(says_more)
    {
        return None;
    }
    // Never a line break, which would press Enter.
    let written: Vec<&str> = first.from_here.split_whitespace().collect();
    let around = |character| character == '"' || QUOTES.contains(&character);
    let text = written.join(" ");
    let text = text.trim_matches(around);
    // Speech-to-text ends everything with a full stop, also what is no
    // sentence. After several sentences it belongs there.
    let several = written
        .iter()
        .rev()
        .skip(1)
        .any(|word| word.ends_with(ENDS));
    let text = if several {
        text
    } else {
        text.strip_suffix(FULL_STOPS).unwrap_or(text)
    };
    let text = text.trim_matches(around);
    (!text.is_empty()).then(|| text.to_owned())
}

/// The keys named after "press". "Press OK" and "press the Save button" name
/// something to click instead, and a lone "x" may be either: those are left
/// to a plan.
fn pressed(spoken: &[&str]) -> Option<sky_core::Action> {
    let mut names: Vec<String> = Vec::new();
    // Someone said that a single character is a key.
    let mut spelled = false;
    let mut rest = spoken;
    while let [word, others @ ..] = rest {
        rest = others;
        let name = match (*word, others) {
            ("key" | "keys" | "letter" | "number", _) => {
                spelled = true;
                continue;
            }
            // "Control plus C", "the down arrow".
            ("arrow" | "and", _) | ("plus", [_, ..]) => continue,
            ("page", [to @ ("up" | "down"), others @ ..]) => {
                rest = others;
                format!("page{to}")
            }
            ("space", ["bar", others @ ..]) => {
                rest = others;
                "space".to_owned()
            }
            ("f", [number, others @ ..]) if number.parse::<u8>().is_ok() => {
                rest = others;
                format!("f{number}")
            }
            ("control", _) => "ctrl".to_owned(),
            ("command", _) => "cmd".to_owned(),
            ("option", _) => "alt".to_owned(),
            ("windows", _) => "win".to_owned(),
            ("escape", _) => "esc".to_owned(),
            ("return", _) => "enter".to_owned(),
            ("spacebar", _) => "space".to_owned(),
            ("minus" | "dash" | "hyphen", _) => "-".to_owned(),
            ("equals", _) => "=".to_owned(),
            (other, _) => other.to_owned(),
        };
        names.push(name);
    }
    let written = names.join("+");
    let keys = parse_keys(&written).ok()?;
    let (last, held) = keys.split_last()?;
    let alone = held.is_empty() && matches!(last, Key::Char(_));
    if keys.len() > MOST_KEYS || !held.iter().all(|key| key.is_modifier()) || (alone && !spelled) {
        return None;
    }
    Some(sky_core::Action::PressKeys { keys, written })
}

/// A name as it was said, if these words are one.
fn name(words: &[Word<'_>], longest: usize) -> Option<String> {
    let mut words = words;
    while let [others @ .., last] = words
        && AFTER_A_NAME.contains(&last.plain.as_str())
    {
        words = others;
    }
    let first = words.first()?;
    if POINTERS.contains(&first.plain.as_str()) || words.len() > longest {
        return None;
    }
    let name: Vec<&str> = words.iter().map(|word| word.said).collect();
    Some(name.join(" "))
}

/// Decides what to do. `called` says that the words were meant for Sky-Dev for
/// sure: the talk key was down, or its name was said with them.
pub fn decide(situation: Situation, said: Said, called: bool) -> Action {
    use Situation::{Idle, Paused, Stepping, Working};
    match (situation, said) {
        (Idle, Said::Greeting) => Action::Greet,
        (_, Said::Nothing | Said::Greeting) => Action::Ignore(Why::Nothing),
        // These are only understood when there is something to do about them.
        (_, Said::Next) => Action::Next,
        (_, Said::Repeat) => Action::Repeat,
        (_, Said::Help) => Action::Help,
        // Until they go on, nothing is looked at. Somebody else may have said it.
        (Paused, Said::DoIt) if !called => Action::Ignore(Why::NeedsName),
        (_, Said::DoIt) => Action::DoIt,
        (_, Said::Clear) => Action::Clear,
        // Also if it only ends what Sky-Dev was about to say.
        (_, Said::Stop) => Action::Stop,
        (Idle, Said::Close) => Action::Close,
        // Somebody in the room may say goodbye to somebody else.
        (Working | Paused | Stepping, Said::Close) if called => Action::Close,
        (Working | Paused | Stepping, Said::Close) => Action::Ignore(Why::Nothing),
        // There is nothing to pause or continue.
        (Idle, Said::Pause | Said::Continue) => Action::Ignore(Why::Nothing),
        // It may be paused only because the mouse was moved. Now they mean it. A step
        // that was said is over in a moment, unless it waits for an answer.
        (Working | Paused | Stepping, Said::Pause) => Action::Pause,
        (Paused | Stepping, Said::Continue) => Action::Resume,
        // It does so already.
        (Working, Said::Continue) => Action::Ignore(Why::Nothing),
        // First of all it stops. Whatever they said with it can wait.
        (Working | Paused | Stepping, Said::Request { stops: true, .. }) => Action::Stop,
        // A step that was said is over in a moment, and the next thing waits
        // for that.
        (Idle | Stepping, Said::Request { text, step, .. }) => {
            step.map_or(Action::Start(text), Action::Take)
        }
        (Working | Paused, Said::Request { text, .. }) if called => Action::Tell(text),
        (Working | Paused, Said::Request { .. }) => Action::Ignore(Why::NeedsName),
    }
}

/// An apostrophe does not: "don't" is one word.
fn ends_a_word(character: char) -> bool {
    character.is_whitespace()
        || (character.is_ascii_punctuation() && character != '\'')
        || matches!(
            character,
            '–' | '—' | '…' | '।' | '，' | '。' | '、' | '¿' | '¡'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str) -> Said {
        Said::Request {
            text: text.to_owned(),
            step: None,
            stops: false,
        }
    }

    fn on(mac: bool) -> Now {
        Now {
            mac,
            ..Now::default()
        }
    }

    fn busy() -> Now {
        Now {
            busy: true,
            ..Now::default()
        }
    }

    /// What a command stands for, on Windows and on a Mac.
    fn command(text: &str) -> [Option<sky_core::Action>; 2] {
        [false, true].map(|mac| match understand(text, &on(mac)) {
            Said::Request {
                step: Some(step), ..
            } => {
                assert_eq!(step.purpose, PURPOSE, "{text}");
                Some(step.action)
            }
            _ => None,
        })
    }

    fn press(written: &str) -> sky_core::Action {
        keys(written).unwrap()
    }

    fn wheel(direction: Direction, steps: u8) -> sky_core::Action {
        sky_core::Action::Scroll {
            place: None,
            direction,
            steps,
        }
    }

    fn open(name: &str) -> sky_core::Action {
        sky_core::Action::OpenApp(name.to_owned())
    }

    fn switch_to(name: &str) -> sky_core::Action {
        sky_core::Action::FocusWindow(name.to_owned())
    }

    #[test]
    fn a_few_words_are_commands() {
        for (text, said) in [
            ("Stop.", Said::Stop),
            ("stop", Said::Stop),
            ("STOP!", Said::Stop),
            ("Stop, stop, stop!", Said::Stop),
            ("Please stop.", Said::Stop),
            ("Stop it now.", Said::Stop),
            ("Stop the task.", Said::Stop),
            ("Sky-Dev, stop.", Said::Stop),
            ("Can you stop?", Said::Stop),
            ("Cancel.", Said::Stop),
            ("Abort!", Said::Stop),
            ("Halt.", Said::Stop),
            ("That's enough!", Said::Stop),
            ("Be quiet, please.", Said::Stop),
            ("Stop talking.", Said::Stop),
            ("Turn it off.", Said::Stop),
            ("Pause.", Said::Pause),
            ("Wait.", Said::Pause),
            ("Hold on.", Said::Pause),
            ("Okay, pause.", Said::Pause),
            ("Continue.", Said::Continue),
            ("Resume.", Said::Continue),
            ("Go on.", Said::Continue),
            ("Carry on.", Said::Continue),
            ("Go ahead.", Said::Continue),
            ("Play.", Said::Continue),
            ("Please continue the task.", Said::Continue),
            ("Close.", Said::Close),
            ("Bye!", Said::Close),
            ("Bye-bye.", Said::Close),
            ("Good night.", Said::Close),
            ("Go to sleep now.", Said::Close),
            ("Okay, that's all, thanks.", Said::Close),
            ("Stop listening.", Said::Close),
        ] {
            assert_eq!(understand(text, &busy()), said, "{text}");
        }
        // Nothing is going on that could be turned off, but Sky-Dev itself.
        for text in ["Turn it off.", "Close", "बंद करो", "ಬಂದ್ ಮಾಡು"] {
            assert_eq!(understand(text, &on(false)), Said::Close, "{text}");
        }
        // These are about something on the screen, or an answer.
        for text in ["Close it.", "Quit that.", "Open it.", "Go ahead.", "Play."] {
            let said = understand(text, &on(false));
            assert_eq!(said, request(text), "{text}");
        }
    }

    #[test]
    fn stop_works_in_a_fright() {
        for text in [
            "No, stop!",
            "Wait, stop!",
            "No no no, stop!",
            "Oh no, stop!",
            "Oh my god, stop!",
            "Hey, stop!",
            "Stop, stop, stop, stop, stop!",
            "Please, please stop it!",
            "Stop it now!",
            "Stop it right now, please!",
            "Stop everything!",
            "Stop right now!",
            "Can you please stop that now?",
            "I said stop!",
            "Stop what you're doing!",
            "Stop typing!",
            "Stop moving the mouse!",
            "Make it stop!",
            "Will you stop!",
            "Just stop already!",
            "Let's stop here.",
            "Stop, wrong!",
            "Halt! Stop!",
            "Cancel, cancel!",
            "No, cancel that!",
            "Enough!",
            "No, that's enough!",
            "That is enough.",
            "Enough of that!",
            "Enough, stop!",
            "No, be quiet!",
            "No, turn it off!",
            "Stop! No, no!",
            "रुको रुको!",
            "अरे रुको!",
            "नहीं, रुको!",
            "नहीं नहीं, रुक जाओ!",
            "रुको, रुको, रुको, रुको, रुको, रुको, रुको!",
            "रुको, नहीं!",
            "अरे यार, इसे रोको!",
            "सब कुछ तुरंत रोक दो!",
            "मैंने कहा रुको!",
            "काम रोको।",
            "बस, रुको!",
            "नहीं, बस!",
            "बस करो यार!",
            "बहुत हो गया!",
            "नहीं, बंद करो!",
            "सब बंद करो!",
            "ಬೇಡ, ನಿಲ್ಲಿಸು!",
            "ಸಾಕು ನಿಲ್ಲಿಸು",
            "ಸಾಕು, ಸಾಕು, ನಿಲ್ಲಿಸಿ!",
            "ಅಯ್ಯೋ, ಇದನ್ನು ನಿಲ್ಲಿಸು!",
            "ಇಲ್ಲ ಇಲ್ಲ, ಸಾಕು!",
            "ಸಾಕು ಬಿಡು!",
            "ಇಷ್ಟು ಸಾಕು.",
            "ಬೇಡ ಬೇಡ, ನಿಲ್ಲಿಸು, ಬೇಡ!",
            "ಕೆಲಸ ನಿಲ್ಲಿಸು.",
            // English in other letters, and the other way round.
            "स्टॉप!",
            "नो नो, स्टॉप!",
            "स्टॉप इट!",
            "ಸ್ಟಾಪ್!",
            "ನೋ, ಸ್ಟಾಪ್!",
            "Ruko, ruko!",
            "Ruko yaar!",
            "Arre, ruk jao!",
            "Bas karo!",
            "Band karo!",
            "Nillisu!",
            // Two languages at once.
            "रुको, stop!",
            "Stop, ನಿಲ್ಲಿಸು!",
        ] {
            assert_eq!(understand(text, &busy()), Said::Stop, "{text}");
        }
        // With something else around it, it takes a task that could be stopped.
        for text in [
            "Stop! That's the wrong one!",
            "Stop, don't send it!",
            "That is the wrong Ana, stop!",
            "What are you doing with my mail? Stop!",
            "When did I say that? Stop!",
            "Don't! Stop!",
            // Its name in the middle, without a mark around it.
            "Stop Jarvis stop!",
            "रुको जार्विस रुको!",
            "Stop, send it to Bob instead.",
            "रुको, यह गलत मेल है!",
            "यह किसी और का है, रुको!",
            "ನಿಲ್ಲಿಸು, ಅದು ಬೇರೆಯವರ ಮೇಲ್!",
        ] {
            for now in [on(false), busy()] {
                let said = understand(text, &now);
                for called in [false, true] {
                    for situation in [Situation::Working, Situation::Paused, Situation::Stepping] {
                        let action = decide(situation, said.clone(), called);
                        assert_eq!(action, Action::Stop, "{text}");
                    }
                    // Nothing goes on, so somebody is talking.
                    let action = decide(Situation::Idle, said.clone(), called);
                    assert_eq!(action, Action::Start(text.to_owned()), "{text}");
                }
            }
        }
    }

    #[test]
    fn what_only_sounds_like_a_stop_is_none() {
        for text in [
            "Don't stop!",
            "Don't stop don't stop!",
            "Stop the timer stop the music.",
            "No, don't stop.",
            "Do not stop now.",
            "Never stop.",
            "Stop the music.",
            "Stop Spotify.",
            "Stop at the first link.",
            "Stop sending mails to Bob.",
            "Where is the next bus stop?",
            "Is it a non-stop flight?",
            "Is that enough?",
            "Scroll down, but don't stop, please.",
            "Cancel my subscription.",
            "If it costs money, stop.",
            "Okay, when you see the photo, stop please.",
            "जब फोटो दिखे, रुको।",
            "मत रुको!",
            "मत रुको मत रुको!",
            "रुको मत।",
            "रुको नहीं।",
            "अरे, रुको नहीं, चलो।",
            "ठहरो नहीं।",
            "इसे बंद करो।",
            "रुकना नहीं।",
            "गाना रोको।",
            "ನಿಲ್ಲಿಸಬೇಡ!",
            "ಹಾಡು ನಿಲ್ಲಿಸು.",
        ] {
            for now in [on(false), busy()] {
                assert_eq!(understand(text, &now), request(text), "{text}");
            }
        }
        // Nothing goes on that somebody could cry out about.
        for text in ["I need to cancel it.", "No, turn it off."] {
            let said = understand(text, &on(false));
            let action = decide(Situation::Idle, said, false);
            assert_eq!(action, Action::Start(text.to_owned()), "{text}");
        }
    }

    #[test]
    fn wait_works_in_a_fright_as_well() {
        for text in [
            "Wait a minute!",
            "Hang on!",
            "Hold on a second.",
            "Stop for a moment.",
            "No, wait!",
            "Wait, no!",
            "Oh no, wait, wait!",
            "Wait, wait, wait, wait, wait!",
            "No, hold on!",
            "नहीं, ठहरो!",
            "नहीं, एक मिनट रुको!",
            "ಇಲ್ಲ, ತಡಿ!",
        ] {
            assert_eq!(understand(text, &busy()), Said::Pause, "{text}");
        }
    }

    /// However politely somebody says it, the task goes on later.
    #[test]
    fn to_wait_a_little_is_not_to_stop() {
        for text in [
            "ज़रा रुको।",
            "ज़रा रुकिए।",
            "थोड़ा रुकिए।",
            "रुको ज़रा।",
            "प्लीज़, ज़रा रुक जाइए।",
            "अरे ज़रा रुको यार!",
            "नहीं, ज़रा रुकिए!",
            "थोड़ी देर रुको।",
            "एक मिनट।",
            "एक मिनट रुकिए।",
            "एक मिनट ठहरिए।",
            "1 मिनट रुको।",
            "रुकिए, एक मिनट।",
            "बस एक मिनट!",
            "दो मिनट।",
            "पाँच मिनट रुको।",
            "ಸ್ವಲ್ಪ ನಿಲ್ಲು.",
            "ಸ್ವಲ್ಪ ನಿಲ್ಲಿ.",
            "ಸ್ವಲ್ಪ ಹೊತ್ತು ಇರಿ.",
            "ಒಂದು ನಿಮಿಷ ಇರಿ.",
            "ಒಂದು ನಿಮಿಷ ತಡೀರಿ.",
            "ತಡಿ, ಒಂದು ನಿಮಿಷ.",
            "Zara ruko.",
        ] {
            assert_eq!(understand(text, &busy()), Said::Pause, "{text}");
        }
        // "Please stop it" and "be quiet for a while" are polite as well.
        for text in [
            "ज़रा रोको!",
            "ज़रा रोकिए।",
            "ज़रा चुप रहो।",
            "ज़रा रुको, stop!",
            "ಸ್ವಲ್ಪ ನಿಲ್ಲಿಸು.",
        ] {
            assert_eq!(understand(text, &busy()), Said::Stop, "{text}");
        }
        // These are about something else, or say not to.
        for text in [
            "पाँच मिनट।",
            "थोड़ी देर।",
            "देर हो गई।",
            "एक मिनट में भेज दो।",
            "5 मिनट बाद रुको।",
            "ज़रा रुको नहीं।",
            "ಐದು ನಿಮಿಷ.",
        ] {
            assert_eq!(understand(text, &busy()), request(text), "{text}");
        }
    }

    #[test]
    fn the_same_words_exist_in_hindi_and_kannada() {
        let guides = Now {
            guides: true,
            guided: true,
            ..busy()
        };
        for (text, said) in [
            ("रुको!", Said::Stop),
            ("रुक जाइए।", Said::Stop),
            ("बस, बस करो।", Said::Stop),
            ("बंद करो", Said::Stop),
            ("एक मिनट।", Said::Pause),
            ("ज़रा रुको", Said::Pause),
            ("जारी रखो।", Said::Next),
            ("हो गया।", Said::Next),
            ("मैंने कर दिया है", Said::Next),
            ("फिर से बोलिए", request("फिर से बोलिए")),
            ("फिर से बताओ।", Said::Repeat),
            ("मुझे मदद चाहिए।", Said::Help),
            ("तुम कर दो", Said::DoIt),
            ("निशान हटा दो", Said::Clear),
            ("बंद हो जाओ।", Said::Close),
            ("सो जाओ", Said::Close),
            ("बाय!", Said::Close),
            ("ठीक है।", Said::Nothing),
            ("धन्यवाद।", Said::Nothing),
            ("देखने के लिए धन्यवाद।", Said::Nothing),
            ("ನಿಲ್ಲಿಸು!", Said::Stop),
            ("ನಿಲ್ಲಿಸಿ.", Said::Stop),
            ("ಸಾಕು", Said::Stop),
            ("ಸ್ವಲ್ಪ ತಡಿ.", Said::Pause),
            ("ಒಂದು ನಿಮಿಷ", Said::Pause),
            ("ಮುಂದುವರಿಸಿ", Said::Next),
            ("ಆಯ್ತು.", Said::Next),
            ("ಮತ್ತೊಮ್ಮೆ", Said::Repeat),
            ("ದಯವಿಟ್ಟು ಸಹಾಯ ಮಾಡಿ", Said::Help),
            ("ನೀವೇ ಮಾಡಿ.", Said::DoIt),
            ("ಗುರುತುಗಳನ್ನು ಅಳಿಸು", Said::Clear),
            ("ಮುಚ್ಚು", Said::Close),
            ("ಬಾಯ್!", Said::Close),
            ("ಸರಿ", Said::Nothing),
            ("ಧನ್ಯವಾದಗಳು", Said::Nothing),
        ] {
            assert_eq!(understand(text, &guides), said, "{text}");
        }
        assert_eq!(understand("जारी रखो।", &busy()), Said::Continue);
        for (text, english) in [
            ("नीचे स्क्रॉल करो।", "scroll down"),
            ("नीचे स्क्रॉल कर दीजिए", "scroll down"),
            ("कॉपी करो", "copy"),
            ("यहाँ क्लिक करो", "click"),
            ("एंटर दबाओ", "press enter"),
            ("टैब बंद करो", "close tab"),
            ("ಕೆಳಗೆ ಸ್ಕ್ರೋಲ್ ಮಾಡಿ", "scroll down"),
            ("ಪೇಸ್ಟ್ ಮಾಡು", "paste"),
            ("ಟ್ಯಾಬ್ ಮುಚ್ಚು", "close tab"),
        ] {
            assert_eq!(command(text), command(english), "{text}");
            assert!(command(text)[0].is_some(), "{text}");
        }
        // More than a command.
        for text in [
            "मेल खोलो और नीचे स्क्रॉल करो",
            "यह फ़ाइल बंद करो",
            "ಈ ಫೈಲ್ ಮುಚ್ಚು",
            "दरवाज़ा खोलो",
        ] {
            assert_eq!(understand(text, &busy()), request(text), "{text}");
        }
    }

    #[test]
    fn every_phrase_is_found_as_it_is_written() {
        for (command, phrases) in INDIAN_COMMANDS {
            for phrase in *phrases {
                let all = words(phrase);
                let core = core(&all);
                let plain: Vec<&str> = core.iter().map(|(_, word)| *word).collect();
                assert!(!plain.is_empty(), "{phrase} is nothing but fillers");
                let found = super::command(&all, &plain);
                assert_eq!(found, Some(*command), "{phrase}");
            }
        }
        for (english, phrases) in INDIAN_STEPS {
            for phrase in *phrases {
                assert_eq!(command(phrase), command(english), "{phrase}");
            }
        }
    }

    #[test]
    fn some_requests_take_the_computer_for_sure() {
        for text in [
            "Open Notepad and write hello.",
            "Can you please close all the windows?",
            "Download the newest invoice.",
            "Show me how to print this.",
            "दरवाज़ा खोलो।",
            "अना को मेल भेज दो",
            "ನೋಟ್‌ಪ್ಯಾಡ್ ತೆರೆಯಿರಿ.",
            "ಅನಾಗೆ ಮೇಲ್ ಕಳುಹಿಸು",
        ] {
            assert!(is_surely_work(text), "{text}");
        }
        for text in [
            "What is the capital of India?",
            "Why do people open windows?",
            "Tell me a story.",
            "Write a poem about rain.",
            "Hello!",
            "भारत की राजधानी क्या है?",
            "एक कहानी सुनाओ",
            "ಭಾರತದ ರಾಜಧಾನಿ ಯಾವುದು?",
            "",
        ] {
            assert!(!is_surely_work(text), "{text}");
        }
    }

    #[test]
    fn whoever_is_done_says_so() {
        for text in [
            "Done.",
            "I'm done!",
            "I did it",
            "हो गया।",
            "ಆಯ್ತು",
            "Okay, done.",
        ] {
            assert!(says_done(text), "{text}");
        }
        for text in ["Yes.", "No", "I am not done", "Stop", ""] {
            assert!(!says_done(text), "{text}");
        }
    }

    #[test]
    fn do_it_is_about_the_guide_only_if_nothing_else_was_asked() {
        let guided = Now {
            guided: true,
            ..Now::default()
        };
        let asked = Now {
            asked: true,
            ..guided.clone()
        };
        // It was asked before the guide began, which goes on.
        let still_guides = Now {
            busy: true,
            ..asked.clone()
        };
        for text in [
            "Do it.",
            "Okay, do it.",
            "You do it.",
            "Can you do that?",
            "Do it for me.",
            "आप कर दो",
            "तुम करो।",
            "मेरे लिए कर दीजिए",
            "ನೀವೇ ಮಾಡಿ.",
        ] {
            for now in [&guided, &still_guides] {
                assert_eq!(understand(text, now), Said::DoIt, "{text}");
            }
            assert_eq!(understand(text, &asked), request(text), "{text}");
        }
        // Without a "do", these are only "you?", "for me" and "by yourself".
        for text in ["आप?", "तुम", "मेरे लिए", "खुद", "ನೀನೇ", "ನನಗಾಗಿ"]
        {
            assert_eq!(understand(text, &guided), request(text), "{text}");
        }
    }

    #[test]
    fn a_short_answer_to_a_question_counts() {
        let asked = Now {
            asked: true,
            ..Now::default()
        };
        // "Shall I turn it off?", "Shall I open it or save it?"
        for text in ["Turn it off.", "बंद करो", "Open.", "Open up.", "खोलो"] {
            assert_eq!(understand(text, &asked), request(text), "{text}");
        }
        // "Shall I cancel it?", "Is that enough?", "For how long?" While it still speaks or
        // works, the same words end that.
        let still_speaks = Now {
            busy: true,
            ..asked.clone()
        };
        for (text, said) in [
            ("Cancel it.", Said::Stop),
            ("That's enough, thanks.", Said::Stop),
            ("कैंसिल कर दो।", Said::Stop),
            ("बस।", Said::Stop),
            ("ಸಾಕು.", Said::Stop),
            ("एक मिनट।", Said::Pause),
        ] {
            assert!(
                matches!(understand(text, &asked), Said::Request { step: None, .. }),
                "{text}"
            );
            assert_eq!(understand(text, &still_speaks), said, "{text}");
            // They have cut the answer short, and the question at its end was never said.
            let has_cut_in = Now {
                cut_short: true,
                ..asked.clone()
            };
            assert_eq!(understand(text, &has_cut_in), said, "{text}");
            assert_eq!(understand("Go ahead.", &has_cut_in), request("Go ahead."));
        }
        for text in ["Stop.", "Stop it!", "रुको", "ನಿಲ್ಲಿಸು"] {
            assert_eq!(understand(text, &asked), Said::Stop, "{text}");
        }
        for text in ["Okay.", "Okay, now.", "ठीक है।", "ಸರಿ."] {
            assert_eq!(understand(text, &asked), request(text), "{text}");
            assert_eq!(understand(text, &on(false)), Said::Nothing, "{text}");
        }
        for text in ["Thank you.", "…", "धन्यवाद"] {
            assert_eq!(understand(text, &asked), Said::Nothing, "{text}");
        }
    }

    #[test]
    fn silence_and_courtesy_mean_nothing() {
        for text in [
            "",
            "   ",
            ".",
            "…",
            "Thank you.",
            "Thanks!",
            "Okay.",
            "Um, uh.",
            // Nobody said these.
            "Thanks for watching!",
            "Thank you so much for watching.",
            "Subtitles by the Amara.org community",
            // It is open already.
            "Open.",
            "Wake up!",
        ] {
            assert_eq!(understand(text, &on(false)), Said::Nothing, "{text}");
        }
    }

    #[test]
    fn everything_else_is_a_request_in_the_speakers_words() {
        for text in [
            "Open the calculator.",
            "Thanks for watching my dog.",
            "Don't stop.",
            "Don’t stop.",
            "Stop the music.",
            "Wait for the page, then press Save.",
            "Play the first video.",
            // Too long to be a command by itself.
            "Okay so now you can please continue.",
            "ಬಾಗಿಲು ತೆರೆಯಿರಿ",
        ] {
            for now in [on(false), on(true), busy()] {
                assert_eq!(understand(text, &now), request(text), "{text}");
            }
        }
    }

    #[test]
    fn some_words_name_one_step_that_is_the_same_everywhere() {
        use Direction::{Down, Left, Right, Up};
        for (text, action) in [
            ("Scroll down.", wheel(Down, 5)),
            ("Please scroll up.", wheel(Up, 5)),
            ("scroll left", wheel(Left, 5)),
            ("Scroll right", wheel(Right, 5)),
            ("Scroll up a bit.", wheel(Up, 2)),
            ("Scroll down a little.", wheel(Down, 2)),
            ("Scroll down a little bit.", wheel(Down, 2)),
            ("Scroll down a lot!", wheel(Down, 10)),
            ("Page down.", press("pagedown")),
            ("page up", press("pageup")),
            ("Next tab.", press("ctrl+tab")),
            ("Previous tab", press("ctrl+shift+tab")),
            ("Press Enter.", press("enter")),
            ("Hit escape", press("esc")),
            ("Press the Tab key.", press("tab")),
            ("Press Ctrl+C.", press("ctrl+c")),
            ("Press control shift T", press("ctrl+shift+t")),
            ("Press Control plus Shift plus T.", press("ctrl+shift+t")),
            ("Press Alt-F4.", press("alt+f4")),
            ("press command space", press("cmd+space")),
            ("Press the down arrow.", press("down")),
            ("Press page down", press("pagedown")),
            ("Press F5.", press("f5")),
            ("press f 11", press("f11")),
            ("Press the A key.", press("a")),
            ("Press the letter Q", press("q")),
            ("press control plus", press("ctrl+plus")),
            ("Press control minus.", press("ctrl+-")),
            ("Press the space bar", press("space")),
            ("Press Windows.", press("win")),
            ("Press shift and tab", press("shift+tab")),
            ("Open Notepad.", open("Notepad")),
            (" Open Notepad ", open("Notepad")),
            ("Launch Visual Studio Code", open("Visual Studio Code")),
            // Every word of a name counts, also the ones that mean nothing
            // elsewhere.
            (
                "Hey Sky-Dev, open Task Manager please.",
                open("Task Manager"),
            ),
            ("Can you open “Paint” now? Thank you!", open("Paint")),
            ("open calculator app", open("calculator")),
            ("Switch to Chrome.", switch_to("Chrome")),
            (
                "Switch to Visual Studio Code window",
                switch_to("Visual Studio Code"),
            ),
        ] {
            let same = Some(action);
            assert_eq!(command(text), [same.clone(), same], "{text}");
        }
    }

    #[test]
    fn a_click_happens_where_the_pointer_is() {
        for (text, kind) in [
            ("Click.", ClickKind::Single),
            ("Click here!", ClickKind::Single),
            ("Now click it.", ClickKind::Single),
            ("Okay, click this please.", ClickKind::Single),
            ("Left click", ClickKind::Single),
            ("Double-click.", ClickKind::Double),
            ("Double click that, please.", ClickKind::Double),
            ("Right click.", ClickKind::Right),
            ("Right-click here", ClickKind::Right),
        ] {
            let same = Some(sky_core::Action::Click {
                kind,
                place: Place::Pointer,
            });
            assert_eq!(command(text), [same.clone(), same], "{text}");
        }
    }

    #[test]
    fn what_is_dictated_is_typed_as_it_was_said() {
        for (text, typed) in [
            ("Type hello world.", "hello world"),
            ("Type Hello World", "Hello World"),
            ("type: 42", "42"),
            ("Type 3.5.", "3.5"),
            ("Please type example.com.", "example.com"),
            ("Type “good morning”.", "good morning"),
            ("Type \"good morning.\"", "good morning"),
            ("Type call me back please.", "call me back please"),
            ("Type how are you?", "how are you?"),
            (
                "Type Dear Ana, I'll be late. See you at 5.",
                "Dear Ana, I'll be late. See you at 5.",
            ),
            ("Type salt and pepper.", "salt and pepper"),
            ("Type ನಮಸ್ಕಾರ.", "ನಮಸ್ಕಾರ"),
            ("Type नमस्ते।", "नमस्ते"),
            // A line break would press Enter.
            ("Type one\ntwo\n", "one two"),
        ] {
            let same = Some(sky_core::Action::TypeText(typed.to_owned()));
            assert_eq!(command(text), [same.clone(), same], "{text}");
        }
    }

    #[test]
    fn a_thanks_is_nothing_and_what_follows_it_still_counts() {
        for thanks in [
            "Thank you",
            "Thank you very much",
            "Thank you so much",
            "Thank you so very much!",
            "Thanks a lot",
            "Thanks a million.",
            "Many thanks",
            "Okay, thanks for your help",
            "No, thank you",
            "Thank you. Thank you very much.",
            "बहुत बहुत धन्यवाद",
            "धन्यवाद जी",
            "आपका बहुत शुक्रिया",
            "थैंक यू सो मच",
            "थैंक्यू वेरी मच",
            "ತುಂಬಾ ಧನ್ಯವಾದಗಳು",
            "ನಿಮಗೆ ಬಹಳ ಧನ್ಯವಾದ",
            "ಥ್ಯಾಂಕ್ ಯೂ ವೆರಿ ಮಚ್",
            "ಥ್ಯಾಂಕ್ಸ್",
        ] {
            let asked = Now {
                asked: true,
                ..Now::default()
            };
            for now in [&Now::default(), &busy(), &asked] {
                assert_eq!(understand(thanks, now), Said::Nothing, "{thanks}");
            }
            assert!(is_noise(thanks), "{thanks}");
            for (and, app) in [
                ("now open Chrome", "Chrome"),
                ("क्रोम खोलो", "Chrome"),
                ("ನೋಟ್‌ಪ್ಯಾಡ್ ತೆರೆ", "Notepad"),
            ] {
                let text = format!("{thanks}, {and}");
                // Either it is done at once, or it is a request in all its words.
                match understand(&text, &Now::default()) {
                    Said::Request {
                        text: said, step, ..
                    } => {
                        assert_eq!(said, text);
                        let opens =
                            |step: Step| step.action == sky_core::Action::OpenApp(app.to_owned());
                        assert!(step.is_none_or(opens), "{text}");
                    }
                    other => panic!("{text}: {other:?}"),
                }
            }
        }
        // These words still mean something in a request.
        for text in [
            "How much is it?",
            "Make it very big",
            "बहुत सारे फोटो दिखाओ",
            "Thanks, Ana.",
        ] {
            let said = understand(text, &Now::default());
            assert!(matches!(said, Said::Request { .. }), "{text}: {said:?}");
        }
    }

    #[test]
    fn a_hello_is_answered_here() {
        for hello in [
            "Hello",
            "hi!",
            "Hey.",
            "Hello, hello?",
            "Hello there",
            "नमस्ते",
            "हैलो",
            "नमस्ते जी",
            "ನಮಸ್ಕಾರ",
            "ಹಲೋ",
            "ಹಾಯ್",
        ] {
            assert_eq!(
                understand(hello, &Now::default()),
                Said::Greeting,
                "{hello}"
            );
            // Somebody else may have come in.
            assert_eq!(understand(hello, &busy()), Said::Nothing, "{hello}");
        }
        // "What shall I write?" "Hello."
        let asked = Now {
            asked: true,
            ..Now::default()
        };
        assert!(matches!(understand("Hello.", &asked), Said::Request { .. }));
        for text in [
            "Hello, open Chrome",
            "Say hello to Ana",
            "हैलो लिखो",
            "ಹಲೋ ಎಂದು ಬರೆ",
        ] {
            let said = understand(text, &Now::default());
            assert!(matches!(said, Said::Request { .. }), "{text}");
        }
        assert_eq!(
            decide(Situation::Idle, Said::Greeting, false),
            Action::Greet
        );
        assert_eq!(
            decide(Situation::Working, Said::Greeting, true),
            Action::Ignore(Why::Nothing)
        );
    }

    #[test]
    fn everyday_commands_need_no_model() {
        let open = |name: &str| Some(sky_core::Action::OpenApp(name.to_owned()));
        for (text, app) in [
            ("Open Chrome.", "Chrome"),
            ("Can you please open WhatsApp?", "WhatsApp"),
            ("क्रोम खोलो", "Chrome"),
            ("कृपया Chrome खोलिए।", "Chrome"),
            ("नोटपैड ओपन करो", "Notepad"),
            ("व्हाट्सएप को खोलो", "WhatsApp"),
            ("ಕ್ರೋಮ್ ತೆರೆ", "Chrome"),
            ("Chrome ಓಪನ್ ಮಾಡಿ.", "Chrome"),
            ("ದಯವಿಟ್ಟು ಕ್ಯಾಲ್ಕುಲೇಟರ್ ಅನ್ನು ತೆರೆಯಿರಿ", "Calculator"),
            ("ವಾಟ್ಸಾಪ್ ಓಪನ್ ಮಾಡು", "WhatsApp"),
        ] {
            assert_eq!(command(text)[0], open(app), "{text}");
        }
        for (text, written) in [
            ("Close this tab", "ctrl+w"),
            ("Go to the next tab", "ctrl+tab"),
            ("Reopen the closed tab", "ctrl+shift+t"),
            ("Open a new window", "ctrl+n"),
            ("Refresh the page", "f5"),
            ("पेज रिफ्रेश करो", "f5"),
            ("सब सेलेक्ट करो", "ctrl+a"),
            ("ज़ूम इन करो", "ctrl+plus"),
            ("विंडो बंद करो", "alt+f4"),
            ("सबसे नीचे जाओ", "ctrl+end"),
            ("ಪೇಜ್ ರಿಫ್ರೆಶ್ ಮಾಡಿ", "f5"),
            ("ವಿಂಡೋ ಮುಚ್ಚು", "alt+f4"),
            ("ಜೂಮ್ ಔಟ್ ಮಾಡು", "ctrl+-"),
            ("ಎಲ್ಲಾ ಸೆಲೆಕ್ಟ್ ಮಾಡಿ", "ctrl+a"),
        ] {
            assert_eq!(command(text)[0], keys(written), "{text}");
        }
        assert_eq!(
            command("Scroll down more")[0],
            Some(wheel(Direction::Down, SCROLL))
        );
        // Each of these takes a look, a plan, or somebody else.
        for text in [
            "Open the door in the picture",
            "दरवाज़ा खोलो",
            "क्रोम खोलो और जूते खोजो",
            "ಕ್ರೋಮ್ ತೆರೆದು ಶೂ ಹುಡುಕು",
            "ಬಾಗಿಲು ತೆರೆ",
            "Print the second page twice",
        ] {
            assert_eq!(command(text)[0], None, "{text}");
        }
    }

    #[test]
    fn again_means_the_last_command() {
        let last = Step {
            action: wheel(Direction::Down, 5),
            purpose: PURPOSE.to_owned(),
        };
        let now = Now {
            last: Some(last.clone()),
            ..Now::default()
        };
        for text in [
            "Again.",
            "again!",
            "Do that again.",
            "Once more, please.",
            "Repeat.",
        ] {
            let said = understand(text, &now);
            assert_eq!(
                said,
                Said::Request {
                    text: text.to_owned(),
                    step: Some(last.clone()),
                    stops: false,
                },
                "{text}"
            );
            assert_eq!(
                decide(Situation::Idle, said, false),
                Action::Take(last.clone()),
                "{text}"
            );
        }
        // Inside a sentence it is not a command.
        for text in ["Open the mail again.", "Not again, please."] {
            assert!(
                matches!(understand(text, &now), Said::Request { step: None, .. }),
                "{text}"
            );
        }
    }

    #[test]
    fn guide_and_drawings_have_words_of_their_own() {
        let guides = Now {
            guides: true,
            guided: true,
            ..busy()
        };
        let drawn = Now {
            drawn: true,
            ..Now::default()
        };
        for (now, text, said) in [
            (&guides, "Next.", Said::Next),
            (&guides, "Next step, please.", Said::Next),
            (&guides, "Done!", Said::Next),
            (&guides, "I'm done.", Said::Next),
            (&guides, "I did it.", Said::Next),
            (&guides, "Okay, what's next?", Said::Next),
            // There is nothing to continue but the next step.
            (&guides, "Go on.", Said::Next),
            (&guides, "Again.", Said::Repeat),
            (&guides, "Say that again.", Said::Repeat),
            (&guides, "Help!", Said::Help),
            (&guides, "I need help.", Said::Help),
            (&guides, "Can you help me?", Said::Help),
            (&guides, "Do it for me.", Said::DoIt),
            (&guides, "Can you do it?", Said::DoIt),
            (&guides, "Stop.", Said::Stop),
            (&guides, "Wait.", Said::Pause),
            // Whoever says this has only heard the step, and not done it yet.
            (&guides, "Okay.", Said::Nothing),
            (&drawn, "Clear.", Said::Clear),
            (&drawn, "Remove the drawings, please.", Said::Clear),
            (&drawn, "Clear the screen", Said::Clear),
        ] {
            assert_eq!(understand(text, now), said, "{text}");
        }
        // The talk key may have taken them away already, or they were never
        // there. In Control, this must not begin to clear something else.
        for now in [&guides, &drawn, &on(false)] {
            for text in [
                "Clear marks.",
                "Clear the marks.",
                "Can you clear the marks, please?",
                "Remove all marks",
                "Hide the mark.",
            ] {
                assert_eq!(understand(text, now), Said::Clear, "{text}");
            }
        }
        // At other times they are ordinary words.
        for text in ["Next.", "Done!", "Clear the drawing.", "Clear."] {
            assert!(
                matches!(
                    understand(text, &on(false)),
                    Said::Request { step: None, .. }
                ),
                "{text}"
            );
        }
        for called in [true, false] {
            for (said, action) in [
                (Said::Next, Action::Next),
                (Said::Repeat, Action::Repeat),
                (Said::Help, Action::Help),
                (Said::DoIt, Action::DoIt),
                (Said::Clear, Action::Clear),
            ] {
                assert_eq!(decide(Situation::Working, said, called), action);
            }
        }
    }

    #[test]
    fn some_words_name_one_step_with_each_systems_own_keys() {
        for (text, windows, mac) in [
            ("Copy.", "ctrl+c", "cmd+c"),
            ("Copy that.", "ctrl+c", "cmd+c"),
            ("Paste.", "ctrl+v", "cmd+v"),
            ("Cut it", "ctrl+x", "cmd+x"),
            ("Undo.", "ctrl+z", "cmd+z"),
            ("Undo that, please.", "ctrl+z", "cmd+z"),
            ("Redo", "ctrl+y", "cmd+shift+z"),
            ("Select all.", "ctrl+a", "cmd+a"),
            ("select everything", "ctrl+a", "cmd+a"),
            ("Save.", "ctrl+s", "cmd+s"),
            ("Save the file.", "ctrl+s", "cmd+s"),
            ("Find", "ctrl+f", "cmd+f"),
            ("New tab.", "ctrl+t", "cmd+t"),
            ("Open a new tab.", "ctrl+t", "cmd+t"),
            ("Open new tab", "ctrl+t", "cmd+t"),
            ("Close the tab.", "ctrl+w", "cmd+w"),
            ("Close this tab", "ctrl+w", "cmd+w"),
            ("Refresh.", "f5", "cmd+r"),
            ("Reload the page.", "f5", "cmd+r"),
            ("Zoom in.", "ctrl+plus", "cmd+plus"),
            ("Zoom out", "ctrl+-", "cmd+-"),
            ("Go back.", "alt+left", "cmd+["),
            ("Go forward", "alt+right", "cmd+]"),
            ("Close the window.", "alt+f4", "cmd+w"),
            ("Scroll to the top.", "ctrl+home", "cmd+up"),
            ("Go to the top of the page", "ctrl+home", "cmd+up"),
            ("Scroll to the bottom", "ctrl+end", "cmd+down"),
            ("Go to the end of the page.", "ctrl+end", "cmd+down"),
        ] {
            assert_eq!(
                command(text),
                [Some(press(windows)), Some(press(mac))],
                "{text}"
            );
        }
    }

    #[test]
    fn what_takes_a_look_or_a_plan_is_not_one_step() {
        for text in [
            "Scroll down and click the first link.",
            "Scroll down slowly.",
            "Scroll.",
            "Scroll to the comments.",
            // These point at something on the screen.
            "Open the first link.",
            "Open the calculator.",
            "Open my documents.",
            "Open it.",
            "Open.",
            "Open, please.",
            "Open Notepad and type hello.",
            "Switch to the other window.",
            "Switch to.",
            // These name something to click.
            "Press OK.",
            "Press the Save button.",
            "Press play.",
            // A key, or the button that closes something?
            "Press X.",
            "Press enter twice.",
            "Press enter control.",
            "Press control alt shift windows X.",
            "Press.",
            "Find the email from John.",
            "Save as PDF.",
            "Copy the first paragraph.",
            "Close the app.",
            "Close.",
            "Go back to the inbox.",
            "Zoom in on the map.",
            "Select all the files.",
            // These describe what to type, say where, or go on after it.
            "Type.",
            "Type my name.",
            "Type a reply to Ana.",
            "Type something nice.",
            "Type the password.",
            "Type hello in the search box.",
            "Type 5 into the first cell.",
            "Type hello and press Enter.",
            "Type hello, then send it.",
            // Something on the screen again.
            "Click OK.",
            "Click okay, please.",
            "Click so.",
            "Click the first link.",
            "Click on Save.",
            "Double-click the folder.",
            "Click twice.",
            // Nothing came before these.
            "Again.",
            "Do that again.",
            "Clear.",
            "Next.",
        ] {
            assert_eq!(command(text), [None, None], "{text}");
        }
    }

    #[test]
    fn what_is_done_depends_on_the_task() {
        use Situation::{Idle, Paused, Stepping, Working};
        let nothing = Action::Ignore(Why::Nothing);
        let open = || request("Open the mail");
        let hello = || request("Hello");
        let said = |text: &str| understand(text, &on(false));
        let step = |text: &str| match said(text) {
            Said::Request {
                step: Some(step), ..
            } => Action::Take(step),
            _ => panic!("{text} is a command"),
        };
        let start = |text: &str| Action::Start(text.to_owned());
        let tell = |text: &str| Action::Tell(text.to_owned());
        for (situation, said, called, action) in [
            (Idle, Said::Nothing, false, nothing.clone()),
            (Working, Said::Nothing, true, nothing.clone()),
            (Idle, Said::Stop, false, Action::Stop),
            (Idle, Said::Pause, true, nothing.clone()),
            (Idle, Said::Continue, false, nothing.clone()),
            (Idle, Said::Close, false, Action::Close),
            (Working, Said::Stop, false, Action::Stop),
            (Paused, Said::Stop, false, Action::Stop),
            (Working, Said::Stop, true, Action::Stop),
            (Working, Said::Pause, false, Action::Pause),
            (Paused, Said::Pause, false, Action::Pause),
            (Paused, Said::Continue, false, Action::Resume),
            (Working, Said::Continue, false, nothing.clone()),
            // Somebody says goodbye at the door.
            (Working, Said::Close, false, nothing.clone()),
            (Working, Said::Close, true, Action::Close),
            (Paused, Said::Close, true, Action::Close),
            // It is awake, so whatever is said is for it.
            (Idle, open(), false, start("Open the mail")),
            (Idle, hello(), false, start("Hello")),
            // What the room says does not change a task.
            (Working, open(), false, Action::Ignore(Why::NeedsName)),
            (Paused, open(), false, Action::Ignore(Why::NeedsName)),
            (Working, open(), true, tell("Open the mail")),
            (Paused, open(), true, tell("Open the mail")),
            // Whoever has said "pause" does not want to be looked at. Taking over from
            // the guide begins with a look.
            (Working, Said::DoIt, false, Action::DoIt),
            (Paused, Said::DoIt, false, Action::Ignore(Why::NeedsName)),
            (Paused, Said::DoIt, true, Action::DoIt),
            (Idle, Said::DoIt, false, Action::DoIt),
            // One step is taken at once.
            (Idle, said("Scroll down"), false, step("Scroll down")),
            (Idle, said("Copy"), false, step("Copy")),
            (Idle, said("Click here"), false, step("Click here")),
            // During a task it is a change to that task, like anything else.
            (
                Working,
                said("Scroll down"),
                false,
                Action::Ignore(Why::NeedsName),
            ),
            (Working, said("Scroll down"), true, tell("Scroll down")),
            // A step that was said is over in a moment. It can be stopped and
            // paused while it waits for an answer, and what comes next is not lost.
            (Stepping, Said::Stop, false, Action::Stop),
            (Stepping, Said::Pause, false, Action::Pause),
            (Stepping, Said::Continue, true, Action::Resume),
            (Stepping, said("Scroll down"), false, step("Scroll down")),
            (Stepping, open(), false, start("Open the mail")),
        ] {
            assert_eq!(
                decide(situation, said.clone(), called),
                action,
                "{situation:?}, {said:?}, called: {called}"
            );
        }
    }

    #[test]
    fn whoever_asks_how_is_shown_how() {
        for (text, shown) in [
            ("Show me how to add a signature.", true),
            ("Can you please show me how to print this?", true),
            ("How do I change the font?", true),
            ("how to make a table in Word", true),
            ("Teach me to use filters.", true),
            ("Explain this page.", true),
            ("What does this button do?", true),
            ("What's this?", true),
            ("What is that icon?", true),
            ("Where is the export button?", true),
            ("Where can I find the settings?", true),
            ("Where do I click to save it?", true),
            ("What is this for, please?", true),
            ("What does this error mean?", true),
            ("What are these numbers?", true),
            ("What do I do here?", true),
            ("What does it say here?", true),
            // These are to be done, or are questions about the world.
            ("What's on my calendar this week?", false),
            ("What is the weather this weekend?", false),
            ("What are my meetings this afternoon?", false),
            ("What are the opening hours of that restaurant?", false),
            ("What is the film that won the prize?", false),
            ("What are my options for a flight to Goa?", false),
            ("Where is the nearest bar?", false),
            ("What is the time here?", false),
            ("Write to Ana how to get to the station.", false),
            ("Show me the photos from Goa.", false),
            ("Open the page that explains filters.", false),
            ("Explain to Ana why I am late.", false),
            ("What is the weather in Delhi?", false),
            ("Where is the nearest bakery?", false),
            ("Scroll down.", false),
            ("", false),
        ] {
            assert_eq!(asks_to_be_shown(text), shown, "{text}");
        }
        for (chosen, used) in [
            (ModeName::Control, ModeName::Guide),
            (ModeName::Background, ModeName::Guide),
            (ModeName::Guide, ModeName::Guide),
            // Whoever wants to see a plan gets one.
            (ModeName::Preview, ModeName::Preview),
        ] {
            assert_eq!(mode_for("How do I print?", chosen), used);
        }
        assert_eq!(mode_for("Print it.", ModeName::Control), ModeName::Control);
        // "Try again" after "Do it for me" does not begin to guide again.
        for (chosen, used) in [
            (ModeName::Guide, ModeName::Control),
            (ModeName::Control, ModeName::Control),
            (ModeName::Preview, ModeName::Preview),
        ] {
            assert_eq!(mode_for("Do it for me: How do I print?", chosen), used);
        }
    }

    #[test]
    fn a_word_from_another_app_leads_to_no_look_at_it() {
        for action in [Action::Next, Action::Help, Action::DoIt] {
            assert_eq!(action.heard_elsewhere(), Action::Ignore(Why::Elsewhere));
        }
        for action in [Action::Stop, Action::Pause, Action::Repeat, Action::Clear] {
            assert_eq!(action.clone().heard_elsewhere(), action);
        }
    }

    #[test]
    fn whatever_is_said_to_a_question_is_the_answer() {
        for text in [
            "Okay.",
            "Go ahead.",
            "Continue.",
            "The resume.",
            "Next.",
            "Now.",
        ] {
            for situation in [Situation::Working, Situation::Paused] {
                let action = decide(situation, understand(text, &busy()), false);
                let answer = Action::Tell(text.to_owned());
                assert_eq!(action.answering(text), answer, "{text}");
            }
        }
        for (text, action) in [
            ("Stop.", Action::Stop),
            ("No, stop it!", Action::Stop),
            ("Wait.", Action::Pause),
            // Something to write down, and an answer to "shall I leave it on?"
            (
                "Tell him: stop, that is my chair.",
                Action::Tell("Tell him: stop, that is my chair.".to_owned()),
            ),
            ("Turn it off.", Action::Tell("Turn it off.".to_owned())),
            ("Enough, stop!", Action::Stop),
            ("बस, रुको!", Action::Stop),
            ("ಸಾಕು, ನಿಲ್ಲಿಸು!", Action::Stop),
            ("ज़रा रुकिए।", Action::Pause),
            ("एक मिनट रुको।", Action::Pause),
            ("…", Action::Ignore(Why::Nothing)),
            // Speech models write this when there was only noise.
            ("Thank you.", Action::Ignore(Why::Nothing)),
            ("Thanks for watching!", Action::Ignore(Why::Nothing)),
            ("Thanks, Ana.", Action::Tell("Thanks, Ana.".to_owned())),
        ] {
            let decided = decide(Situation::Working, understand(text, &busy()), false);
            assert_eq!(decided.answering(text), action, "{text}");
        }
        // "Shall I move the call or cancel it?", "Anything else?", "For how long?" Whoever
        // answers does not want the task to end. At any other time, these do that.
        for text in [
            "Cancel it.",
            "No, cancel that!",
            "Abort.",
            "That's enough.",
            "बस।",
            "नहीं, बस।",
            "इतना काफी है।",
            "बहुत हो गया।",
            "कैंसिल कर दो।",
            "रद्द कर दीजिए।",
            "एक मिनट।",
            "ಸಾಕು.",
            "ಇಲ್ಲ, ಸಾಕು.",
            "ರದ್ದು ಮಾಡಿ.",
            "ಒಂದು ನಿಮಿಷ.",
            // With the talk key, these would close it at any other time.
            "Okay, that's all, thanks.",
            "Close.",
            "ಮುಚ್ಚು",
        ] {
            let decided = decide(Situation::Working, understand(text, &busy()), true);
            assert!(
                matches!(decided, Action::Stop | Action::Pause | Action::Close),
                "{text}: {decided:?}"
            );
            assert_eq!(decided.answering(text), Action::Tell(text.to_owned()));
        }
        for text in [
            "Bye.",
            "Go to sleep.",
            "Stop listening.",
            "बंद हो जाओ।",
            "ಬಾಯ್",
        ] {
            let decided = decide(Situation::Working, understand(text, &busy()), true);
            assert_eq!(decided.answering(text), Action::Close, "{text}");
        }
    }

    #[test]
    fn the_log_never_gets_the_words() {
        let secret = "my bank password is 1234";
        for action in [
            Action::Start(secret.to_owned()),
            Action::Tell(secret.to_owned()),
            Action::Take(Step {
                action: open(secret),
                purpose: PURPOSE.to_owned(),
            }),
        ] {
            assert!(!action.name().contains("bank"));
        }
    }
}
