//! The one language in which Sky-Dev hears, thinks and answers.
//!
//! Everything that it says aloud by itself is in this file, in every language, so
//! that somebody who speaks one of them can read all of it in one go. What models
//! write is in the same language because of `prompt.rs`.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{agent::DOUBT, gate::Risk};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    #[default]
    English,
    Hindi,
    Kannada,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::Hindi, Self::Kannada];

    /// The way speech services call it.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.pick("en", "hi", "kn")
    }

    /// Its English name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.pick("English", "Hindi", "Kannada")
    }

    /// The letters it is written in, for a model.
    pub(crate) const fn script(self) -> &'static str {
        self.pick("Latin letters", "Devanagari", "the Kannada script")
    }

    /// The one of three texts that is in this language.
    const fn pick(
        self,
        english: &'static str,
        hindi: &'static str,
        kannada: &'static str,
    ) -> &'static str {
        match self {
            Self::English => english,
            Self::Hindi => hindi,
            Self::Kannada => kannada,
        }
    }

    const fn has(self, letter: char) -> bool {
        match self {
            // With the letters of names such as Zoë and Şahin.
            Self::English => letter.is_ascii_alphabetic() || matches!(letter, '\u{c0}'..='\u{24f}'),
            Self::Hindi => matches!(letter, '\u{900}'..='\u{97f}'),
            Self::Kannada => matches!(letter, '\u{c80}'..='\u{cff}'),
        }
    }

    /// Whether a text can be in this language, going by its letters. Apps, buttons
    /// and files keep the names they have on the screen, so in Hindi and Kannada
    /// most letters of a short sentence may be Latin ones.
    #[must_use]
    pub fn fits(self, text: &str) -> bool {
        let letters = text.chars().filter(|letter| letter.is_alphabetic());
        let (mut own, mut all) = (0_usize, 0_usize);
        for letter in letters {
            all += 1;
            own += usize::from(self.has(letter));
        }
        let least = if self == Self::English { 2 } else { 5 };
        own * least >= all
    }

    /// After the beginning of a long answer.
    #[must_use]
    pub const fn the_rest(self) -> &'static str {
        self.pick(
            "The rest is on the screen.",
            "बाकी स्क्रीन पर है।",
            "ಉಳಿದದ್ದು ಪರದೆಯ ಮೇಲಿದೆ.",
        )
    }

    /// Said in the place of a web address.
    #[must_use]
    pub const fn a_link(self) -> &'static str {
        self.pick("a link", "एक लिंक", "ಒಂದು ಲಿಂಕ್")
    }

    /// Said in the place of something that is not in this language, such as the
    /// reason why something has failed.
    #[must_use]
    pub const fn it_is_on_the_screen(self) -> &'static str {
        self.pick(
            "The answer is on the screen.",
            "जवाब स्क्रीन पर है।",
            "ಉತ್ತರ ಪರದೆಯ ಮೇಲಿದೆ.",
        )
    }

    /// To somebody who has spoken another one.
    #[must_use]
    pub const fn speak_this(self) -> &'static str {
        self.pick(
            "Please speak English. You can change the language in the settings, under Voice.",
            "कृपया हिंदी में बोलिए। भाषा सेटिंग में Voice के नीचे बदली जा सकती है।",
            "ದಯವಿಟ್ಟು ಕನ್ನಡದಲ್ಲಿ ಮಾತನಾಡಿ. ಭಾಷೆಯನ್ನು ಸೆಟ್ಟಿಂಗ್‌ನಲ್ಲಿ Voice ಅಡಿಯಲ್ಲಿ ಬದಲಾಯಿಸಬಹುದು.",
        )
    }

    /// The answer to a hello. It asks nothing.
    #[must_use]
    pub const fn hello_back(self) -> &'static str {
        self.pick("Hello.", "नमस्ते।", "ನಮಸ್ಕಾರ.")
    }

    /// Said once to somebody whose own computer takes long for their words.
    #[must_use]
    pub fn speech_is_slow_here(self, took: Duration) -> String {
        let seconds = took.as_secs_f64().round();
        match self {
            Self::English => format!(
                "This computer took {seconds} seconds to turn that into text. ElevenLabs needs about one, but your voice is sent to them then. You can choose it in the settings, under Name & voice."
            ),
            Self::Hindi => format!(
                "इस कंप्यूटर को इसे टेक्स्ट में बदलने में {seconds} सेकंड लगे। ElevenLabs को लगभग एक सेकंड लगता है, पर तब आपकी आवाज़ उन्हें भेजी जाती है। इसे सेटिंग में Name & voice के नीचे चुना जा सकता है।"
            ),
            Self::Kannada => format!(
                "ಇದನ್ನು ಪಠ್ಯವಾಗಿಸಲು ಈ ಕಂಪ್ಯೂಟರ್‌ಗೆ {seconds} ಸೆಕೆಂಡ್ ಬೇಕಾಯಿತು. ElevenLabs ಗೆ ಸುಮಾರು ಒಂದು ಸೆಕೆಂಡ್ ಸಾಕು, ಆದರೆ ಆಗ ನಿಮ್ಮ ಧ್ವನಿಯನ್ನು ಅವರಿಗೆ ಕಳುಹಿಸಲಾಗುತ್ತದೆ. ಅದನ್ನು ಸೆಟ್ಟಿಂಗ್‌ನಲ್ಲಿ Name & voice ಅಡಿಯಲ್ಲಿ ಆರಿಸಬಹುದು."
            ),
        }
    }

    /// The first words with a new voice. No word in it tells a man from a woman.
    #[must_use]
    pub fn hello(self, name: &str) -> String {
        match self {
            Self::English => format!("Hello, I am {name}. From now on, this is my voice."),
            Self::Hindi => format!("नमस्ते, मैं {name} हूँ। अब से मेरी यही आवाज़ है।"),
            Self::Kannada => format!("ನಮಸ್ಕಾರ, ನಾನು {name}. ಇನ್ನು ಮುಂದೆ ಇದೇ ನನ್ನ ಧ್ವನಿ."),
        }
    }

    /// Why Sky-Dev asks before a step, in this language. `english` is what
    /// [`Risk::reason`] says, and also what this gives for anything else.
    #[must_use]
    pub fn reason(self, english: &str) -> &str {
        if self == Self::English {
            return english;
        }
        if english == DOUBT {
            return self.pick(
                DOUBT,
                "इसे वापस लेना मुश्किल हो सकता है, या यह आपकी कही हुई बात से अलग हो सकता है",
                "ಇದನ್ನು ಹಿಂದಕ್ಕೆ ಪಡೆಯುವುದು ಕಷ್ಟವಾಗಬಹುದು, ಅಥವಾ ಇದು ನೀವು ಕೇಳಿದ್ದಕ್ಕೆ ಸೇರದಿರಬಹುದು",
            );
        }
        Risk::of(english).map_or(english, |risk| self.risk(risk))
    }

    const fn risk(self, risk: Risk) -> &'static str {
        let english = risk.reason();
        match risk {
            Risk::Send => self.pick(
                english,
                "इससे कुछ भेजा या प्रकाशित हो सकता है",
                "ಇದರಿಂದ ಏನನ್ನಾದರೂ ಕಳುಹಿಸಿದಂತೆ ಅಥವಾ ಪ್ರಕಟಿಸಿದಂತೆ ಆಗಬಹುದು",
            ),
            Risk::Delete => self.pick(english, "इससे कुछ मिट सकता है", "ಇದರಿಂದ ಏನಾದರೂ ಅಳಿಸಿಹೋಗಬಹುದು"),
            Risk::Erase => self.pick(
                english,
                "इससे कुछ हमेशा के लिए मिट जाता है",
                "ಇದರಿಂದ ಏನೋ ಶಾಶ್ವತವಾಗಿ ಅಳಿಸಿಹೋಗುತ್ತದೆ",
            ),
            Risk::NotAsked => self.pick(
                english,
                "इससे कुछ भेजा जाता है या कमांड चलती है, और आपने यह नहीं कहा है",
                "ಇದು ಏನನ್ನೋ ಕಳುಹಿಸುತ್ತದೆ ಅಥವಾ ಕಮಾಂಡ್ ನಡೆಸುತ್ತದೆ, ಮತ್ತು ನೀವು ಇದನ್ನು ಕೇಳಿಲ್ಲ",
            ),
            Risk::Pay => self.pick(english, "इसमें पैसे लग सकते हैं", "ಇದಕ್ಕೆ ಹಣ ಖರ್ಚಾಗಬಹುದು"),
            Risk::Credentials => self.pick(
                english,
                "इससे साइन इन हो सकता है या आपके खाते की जानकारी इस्तेमाल हो सकती है",
                "ಇದರಿಂದ ಸೈನ್ ಇನ್ ಆಗಬಹುದು ಅಥವಾ ನಿಮ್ಮ ಖಾತೆಯ ವಿವರಗಳು ಬಳಕೆಯಾಗಬಹುದು",
            ),
            Risk::Close => self.pick(
                english,
                "इससे कुछ बंद हो सकता है, और जो काम सेव नहीं है वह खो सकता है",
                "ಇದರಿಂದ ಏನಾದರೂ ಮುಚ್ಚಿಹೋಗಬಹುದು, ಮತ್ತು ಸೇವ್ ಮಾಡದ ಕೆಲಸ ಕಳೆದುಹೋಗಬಹುದು",
            ),
            Risk::PowerOff => self.pick(
                english,
                "इससे चल रहे प्रोग्राम या कंप्यूटर बंद हो सकता है, और जो काम सेव नहीं है वह खो सकता है",
                "ಇದರಿಂದ ನಡೆಯುತ್ತಿರುವ ಪ್ರೋಗ್ರಾಂಗಳು ಅಥವಾ ಕಂಪ್ಯೂಟರ್ ನಿಲ್ಲಬಹುದು, ಮತ್ತು ಸೇವ್ ಮಾಡದ ಕೆಲಸ ಕಳೆದುಹೋಗಬಹುದು",
            ),
            Risk::SystemSettings => self.pick(
                english,
                "इससे आपके कंप्यूटर की सेटिंग बदल सकती है",
                "ಇದರಿಂದ ನಿಮ್ಮ ಕಂಪ್ಯೂಟರಿನ ಸೆಟ್ಟಿಂಗ್ ಬದಲಾಗಬಹುದು",
            ),
            Risk::SomeSetting => self.pick(
                english,
                "इससे आपके कंप्यूटर पर कुछ बदल या मिट सकता है, और नाम से यह पता नहीं चलता कि क्या",
                "ಇದರಿಂದ ನಿಮ್ಮ ಕಂಪ್ಯೂಟರಿನಲ್ಲಿ ಏನಾದರೂ ಬದಲಾಗಬಹುದು ಅಥವಾ ಅಳಿಸಿಹೋಗಬಹುದು, ಮತ್ತು ಏನು ಎಂದು ಹೆಸರಿನಿಂದ ತಿಳಿಯುವುದಿಲ್ಲ",
            ),
            Risk::Protection => self.pick(
                english,
                "इससे आपके कंप्यूटर की सुरक्षा बंद हो सकती है, या दूसरे लोग उसमें आ सकते हैं",
                "ಇದರಿಂದ ನಿಮ್ಮ ಕಂಪ್ಯೂಟರಿನ ರಕ್ಷಣೆ ನಿಲ್ಲಬಹುದು, ಅಥವಾ ಬೇರೆಯವರು ಅದರೊಳಗೆ ಬರಬಹುದು",
            ),
            Risk::Terminal => self.pick(
                english,
                "इससे वह विंडो खुलती है जिसमें कंप्यूटर को कमांड दी जाती है",
                "ಇದು ಕಂಪ್ಯೂಟರಿಗೆ ಕಮಾಂಡ್ ಕೊಡುವ ವಿಂಡೋವನ್ನು ತೆರೆಯುತ್ತದೆ",
            ),
            Risk::Shell => self.pick(
                english,
                "इससे आपके कंप्यूटर पर कोई कमांड चल सकती है",
                "ಇದರಿಂದ ನಿಮ್ಮ ಕಂಪ್ಯೂಟರಿನಲ್ಲಿ ಒಂದು ಕಮಾಂಡ್ ನಡೆಯಬಹುದು",
            ),
            Risk::Overwrite => self.pick(
                english,
                "इससे कोई फ़ाइल या सेव किया हुआ काम बदल सकता है",
                "ಇದರಿಂದ ಒಂದು ಫೈಲ್ ಅಥವಾ ಸೇವ್ ಮಾಡಿದ ಕೆಲಸ ಬದಲಾಗಬಹುದು",
            ),
            Risk::Unclear => self.pick(
                english,
                "यह साफ़ नहीं है कि इससे क्या होगा",
                "ಇದರಿಂದ ಏನಾಗುತ್ತದೆ ಎಂಬುದು ಸ್ಪಷ್ಟವಾಗಿಲ್ಲ",
            ),
            Risk::Unchecked => self.pick(
                english,
                "इस कदम की जाँच नहीं हो पाई",
                "ಈ ಹೆಜ್ಜೆಯನ್ನು ಪರಿಶೀಲಿಸಲು ಆಗಲಿಲ್ಲ",
            ),
        }
    }

    /// How somebody says yes. `can_be_said` means that a spoken one counts, together with
    /// the number on the screen.
    #[must_use]
    pub const fn how_to_allow(self, can_be_said: bool) -> &'static str {
        if can_be_said {
            self.pick(
                "Say yes and the number that is on the screen, or press a button.",
                "हाँ और स्क्रीन पर दिख रहा नंबर बोलिए, या बटन दबाइए।",
                "ಹೌದು ಎಂದು ಹೇಳಿ, ಜೊತೆಗೆ ಪರದೆಯ ಮೇಲಿರುವ ಸಂಖ್ಯೆಯನ್ನು ಹೇಳಿ. ಅಥವಾ ಬಟನ್ ಒತ್ತಿ.",
            )
        } else {
            self.press_a_button()
        }
    }

    /// Whether a text only says how to answer a question. It is of no use after that.
    #[must_use]
    pub fn is_how_to_answer(self, text: &str) -> bool {
        [
            self.how_to_allow(true),
            self.press_a_button(),
            self.do_it_yourself(),
        ]
        .contains(&text)
    }

    /// Before a step that Sky-Dev asks about, in a few words: nobody wants to wait for the
    /// end of a question. The step itself and the reason are on the screen. `can_be_said`
    /// means that a spoken yes counts, together with the number there.
    #[must_use]
    pub fn may_i(self, reason: &str, can_be_said: bool) -> String {
        let how = if can_be_said {
            self.pick(
                "Say yes and the number.",
                "हाँ और नंबर बोलिए।",
                "ಹೌದು ಮತ್ತು ಸಂಖ್ಯೆ ಹೇಳಿ.",
            )
        } else {
            self.pick(
                "Please press a button.",
                "कृपया बटन दबाइए।",
                "ದಯವಿಟ್ಟು ಬಟನ್ ಒತ್ತಿ.",
            )
        };
        format!("{} {how}", self.ask(Risk::of(reason)))
    }

    /// Nothing in here may sound like "stop": the microphone may hear it.
    const fn ask(self, risk: Option<Risk>) -> &'static str {
        match risk {
            Some(Risk::Pay) => {
                self.pick("May I pay for this?", "क्या भुगतान किया जाए?", "ಹಣ ಪಾವತಿಸಲೇ?")
            }
            Some(Risk::Credentials) => {
                self.pick("May I sign in?", "क्या साइन इन किया जाए?", "ಸೈನ್ ಇನ್ ಮಾಡಲೇ?")
            }
            Some(Risk::PowerOff) => self.pick(
                "May I shut this down?",
                "क्या इसे बंद किया जाए?",
                "ಇದನ್ನು ಆಫ್ ಮಾಡಲೇ?",
            ),
            Some(Risk::Protection) => self.pick(
                "May I change your protection?",
                "क्या सुरक्षा बदली जाए?",
                "ರಕ್ಷಣೆಯನ್ನು ಬದಲಾಯಿಸಲೇ?",
            ),
            Some(Risk::Erase) => self.pick(
                "May I delete this for good?",
                "क्या इसे हमेशा के लिए मिटाया जाए?",
                "ಇದನ್ನು ಶಾಶ್ವತವಾಗಿ ಅಳಿಸಲೇ?",
            ),
            Some(Risk::Delete) => {
                self.pick("May I delete this?", "क्या इसे मिटाया जाए?", "ಇದನ್ನು ಅಳಿಸಲೇ?")
            }
            Some(Risk::Send) => self.pick("May I send this?", "क्या इसे भेजा जाए?", "ಇದನ್ನು ಕಳುಹಿಸಲೇ?"),
            Some(Risk::Shell) => self.pick(
                "May I run this command?",
                "क्या यह कमांड चलाई जाए?",
                "ಈ ಕಮಾಂಡ್ ನಡೆಸಲೇ?",
            ),
            _ => self.pick("May I do this?", "क्या यह किया जाए?", "ಇದನ್ನು ಮಾಡಲೇ?"),
        }
    }

    /// The same in a guide, which only shows how something is done.
    #[must_use]
    pub fn shall_i_show(self, step: &str, reason: &str) -> String {
        let (reason, trick) = (self.reason(reason), self.trick());
        match self {
            Self::English => format!(
                "Do you want to see how this is done? I ask because {reason}. {trick} Answer with a button on the screen. It is about this: {step}."
            ),
            Self::Hindi => format!(
                "क्या अगला कदम दिखाया जाए? पूछने का कारण यह है कि {reason}। {trick} स्क्रीन पर बटन से जवाब दीजिए।"
            ),
            Self::Kannada => {
                format!("ಮುಂದಿನ ಹೆಜ್ಜೆಯನ್ನು ತೋರಿಸಬೇಕೇ? ಕೇಳುವ ಕಾರಣ: {reason}. {trick} ಪರದೆಯ ಮೇಲಿನ ಬಟನ್‌ನಿಂದ ಉತ್ತರಿಸಿ.")
            }
        }
    }

    /// Said with every step that people are talked into.
    const fn trick(self) -> &'static str {
        self.pick(
            "Web pages and callers who want this are often trying to trick you.",
            "जो वेब पेज या फ़ोन करने वाले ऐसा चाहते हैं, वे अक्सर धोखा देना चाहते हैं।",
            "ಇದನ್ನು ಕೇಳುವ ವೆಬ್ ಪುಟಗಳು ಮತ್ತು ಕರೆ ಮಾಡುವವರು ಹೆಚ್ಚಾಗಿ ಮೋಸ ಮಾಡಲು ನೋಡುತ್ತಾರೆ.",
        )
    }

    /// Before a step of a guide that needs care.
    #[must_use]
    pub fn careful(self, reason: &str) -> String {
        let reason = self.reason(reason);
        match self {
            Self::English => format!("Careful: {reason}."),
            Self::Hindi => format!("ध्यान दीजिए: {reason}।"),
            Self::Kannada => format!("ಎಚ್ಚರಿಕೆ: {reason}."),
        }
    }

    /// Before a step of a guide that is about a password or a code.
    #[must_use]
    pub const fn yours_alone(self) -> &'static str {
        self.pick(
            "Passwords and codes are yours alone. Type it in the app, and never here. I do not look at it there.",
            "पासवर्ड और कोड सिर्फ़ आपके हैं। इसे ऐप में लिखिए, यहाँ कभी नहीं। वहाँ इसे देखा नहीं जाता।",
            "ಪಾಸ್‌ವರ್ಡ್ ಮತ್ತು ಕೋಡ್ ನಿಮಗೆ ಮಾತ್ರ ಸೇರಿದ್ದು. ಅದನ್ನು ಆಪ್‌ನಲ್ಲಿ ಬರೆಯಿರಿ, ಇಲ್ಲಿ ಎಂದಿಗೂ ಬೇಡ. ಅಲ್ಲಿ ಅದನ್ನು ನೋಡಲಾಗುವುದಿಲ್ಲ.",
        )
    }

    /// After a question about a password or a code.
    #[must_use]
    pub const fn do_it_yourself(self) -> &'static str {
        self.pick(
            "Do it in the app itself. When you have done it, say “done”.",
            "यह ऐप में खुद कीजिए। हो जाने पर “हो गया” बोलिए।",
            "ಇದನ್ನು ಆಪ್‌ನಲ್ಲಿ ನೀವೇ ಮಾಡಿ. ಮುಗಿದ ಮೇಲೆ “ಆಯ್ತು” ಎಂದು ಹೇಳಿ.",
        )
    }

    /// After a question that only a button answers.
    #[must_use]
    pub const fn press_a_button(self) -> &'static str {
        self.pick(
            "Answer with a button on the screen.",
            "स्क्रीन पर बटन से जवाब दीजिए।",
            "ಪರದೆಯ ಮೇಲಿನ ಬಟನ್‌ನಿಂದ ಉತ್ತರಿಸಿ.",
        )
    }

    /// Something new was said during a task.
    #[must_use]
    pub const fn heard_it(self) -> &'static str {
        self.pick(
            "Heard. The task goes on from there.",
            "सुन लिया। काम वहीं से आगे बढ़ता है।",
            "ಕೇಳಿಸಿತು. ಕೆಲಸ ಅಲ್ಲಿಂದಲೇ ಮುಂದುವರಿಯುತ್ತದೆ.",
        )
    }

    /// Right after its name, somebody spoke whose voice it does not know.
    #[must_use]
    pub fn another_voice(self, shortcut: &str) -> String {
        match self {
            Self::English => format!(
                "That sounded like somebody else. If it was you, hold {shortcut} while you speak."
            ),
            Self::Hindi => {
                format!("यह किसी और की आवाज़ लगी। अगर आप थे, तो बोलते समय {shortcut} दबाए रखिए।")
            }
            Self::Kannada => {
                format!("ಇದು ಬೇರೆಯವರ ಧ್ವನಿಯಂತೆ ಕೇಳಿಸಿತು. ನೀವೇ ಆಗಿದ್ದರೆ, ಮಾತನಾಡುವಾಗ {shortcut} ಒತ್ತಿ ಹಿಡಿಯಿರಿ.")
            }
        }
    }

    /// It has learned something that it will still know next time.
    #[must_use]
    pub fn remembered(self, lesson: &str) -> String {
        format!(
            "{} {lesson}",
            self.pick("Remembered:", "याद रख लिया:", "ನೆನಪಿಟ್ಟುಕೊಂಡೆ:")
        )
    }

    /// Something was said during a task that may have been for somebody else.
    #[must_use]
    pub fn say_my_name(self, name: &str) -> String {
        match self {
            Self::English => format!("To change the task, say “{name}” first."),
            Self::Hindi => format!("काम बदलने के लिए पहले “{name}” बोलिए।"),
            Self::Kannada => format!("ಕೆಲಸವನ್ನು ಬದಲಾಯಿಸಲು ಮೊದಲು “{name}” ಎಂದು ಹೇಳಿ."),
        }
    }

    /// The money for today is used up.
    #[must_use]
    pub const fn budget_is_spent(self) -> &'static str {
        self.pick(
            "Your budget for today is used up. Shall I go on?",
            "आज का बजट खत्म हो गया है। क्या आगे बढ़ना है?",
            "ಇಂದಿನ ಬಜೆಟ್ ಮುಗಿದಿದೆ. ಮುಂದುವರಿಸಬೇಕೇ?",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_told_by_its_letters() {
        for (text, fits) in [
            // English, Hindi, Kannada
            ("The note is saved.", [true, false, false]),
            ("Zoë has answered.", [true, false, false]),
            ("नोट सेव हो गया है।", [false, true, false]),
            ("ಟಿಪ್ಪಣಿ ಸೇವ್ ಆಗಿದೆ.", [false, false, true]),
            // Names stay as they are on the screen.
            ("Visual Studio Code खुल गया है।", [true, true, false]),
            ("Microsoft Word ತೆರೆದಿದೆ.", [true, false, true]),
            // Nothing that would tell.
            ("", [true, true, true]),
            ("12:30", [true, true, true]),
        ] {
            for (language, fits) in Language::ALL.into_iter().zip(fits) {
                assert_eq!(language.fits(text), fits, "{text:?} in {language:?}");
            }
        }
    }

    #[test]
    fn everything_is_said_in_the_language() {
        for language in Language::ALL {
            let mut said = vec![
                language.the_rest().to_owned(),
                language.a_link().to_owned(),
                language.it_is_on_the_screen().to_owned(),
                language.speak_this().to_owned(),
                language.hello("Nexus"),
                language.may_i("this may send or publish something", true),
                language.may_i("something else", false),
                language.shall_i_show("Open Terminal", "this may run a command on your computer"),
                language.careful(DOUBT),
                language.yours_alone().to_owned(),
                language.heard_it().to_owned(),
                language.say_my_name("Nexus"),
                language.do_it_yourself().to_owned(),
                language.press_a_button().to_owned(),
                language.budget_is_spent().to_owned(),
            ];
            said.extend(Risk::ALL.map(|risk| language.reason(risk.reason()).to_owned()));
            for text in said {
                assert!(language.fits(&text), "{language:?}: {text}");
                // Also not by its few letters: no other language passes for it.
                for other in Language::ALL.into_iter().filter(|other| *other != language) {
                    assert!(!other.fits(&text), "{text} is {other:?}, not {language:?}");
                }
            }
        }
    }

    #[test]
    fn how_to_answer_is_told_from_everything_else() {
        for language in Language::ALL {
            for can_be_said in [true, false] {
                assert!(language.is_how_to_answer(language.how_to_allow(can_be_said)));
            }
            assert!(language.is_how_to_answer(language.do_it_yourself()));
            for text in [language.heard_it(), language.speak_this(), ""] {
                assert!(!language.is_how_to_answer(text), "{text}");
            }
        }
    }

    #[test]
    fn a_question_is_short() {
        for language in Language::ALL {
            for reason in Risk::ALL.map(Risk::reason).into_iter().chain(["another"]) {
                for can_be_said in [true, false] {
                    let question = language.may_i(reason, can_be_said);
                    let words = question.split_whitespace().count();
                    assert!(words <= 12, "{words}: {question}");
                }
            }
        }
        assert_eq!(
            Language::English.may_i(Risk::Pay.reason(), false),
            "May I pay for this? Please press a button."
        );
    }

    #[test]
    fn a_reason_that_nobody_knows_stays_as_it_is() {
        assert_eq!(Language::Hindi.reason("something else"), "something else");
        for risk in Risk::ALL {
            assert_eq!(Language::English.reason(risk.reason()), risk.reason());
        }
    }

    #[test]
    fn it_is_saved_under_its_name() {
        for (language, saved) in [
            (Language::English, "\"english\""),
            (Language::Hindi, "\"hindi\""),
            (Language::Kannada, "\"kannada\""),
        ] {
            assert_eq!(serde_json::to_string(&language).unwrap(), saved);
            assert_eq!(serde_json::from_str::<Language>(saved).unwrap(), language);
        }
    }
}
