pub type Result<T> = std::result::Result<T, PlatformError>;

/// Each message says what happened and what to do next.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlatformError {
    #[error("Sky-Dev is not allowed to {0} yet. Allow it under Permissions, then try again.")]
    NotAllowed(&'static str),
    #[error("No window is in front. Click the window you want, then try again.")]
    NoWindow,
    #[error("That display is no longer connected. Try again.")]
    DisplayGone,
    #[error("{0} took too long. The app in front may be busy. Try again in a moment.")]
    TimedOut(&'static str),
    #[error(
        "The system refused Sky-Dev's mouse or keyboard input. The window in front may belong to an app that runs as administrator. Ask the person to do this step, or to open that app again without administrator rights."
    )]
    InputRefused,
    #[error("There is no key for “{0}” on this keyboard layout. Type it as text instead.")]
    NoSuchKey(char),
    #[error("There is no app called “{0}” on this computer. Check the name.")]
    NoSuchApp(String),
    #[error("No window is called “{title}”. Open windows: {open}.")]
    NoSuchWindow { title: String, open: String },
    #[error("That control is not there any more. Look at the window again.")]
    ControlGone,
    #[error("That control has changed since it was last seen. Look at the window again.")]
    ControlChanged,
    #[error(
        "Something else lies over that control. Close or move what is in the way, then try again."
    )]
    Covered,
    #[error("That is a password field. Only the person may type in it.")]
    PasswordField,
    #[error("That is one of Sky-Dev's own windows, which it does not use itself.")]
    OwnWindow,
    #[error(
        "The person does not let Sky-Dev see that app. Work in one that can be seen, or ask them."
    )]
    HiddenApp,
    #[error("This is not possible in the background. It needs the mouse or keyboard.")]
    NeedsControl,
    #[error("The person started using the computer in the middle of this step.")]
    Interrupted,
    /// Says why, and what to do next, without the last full stop.
    #[error("Sky-Dev could not say that aloud: {0}.")]
    NoVoice(String),
    #[error("{action} failed: {reason}. Try again, and restart your computer if it keeps failing.")]
    System {
        action: &'static str,
        reason: String,
    },
}

impl PlatformError {
    /// What happened, for the log. That one holds no names of windows, and
    /// nothing that was typed or said.
    #[must_use]
    pub fn for_log(&self) -> String {
        match self {
            Self::NoSuchKey(_) => "no such key".to_owned(),
            Self::NoSuchApp(_) => "no such app".to_owned(),
            Self::NoSuchWindow { .. } => "no such window".to_owned(),
            other => other.to_string(),
        }
    }

    pub fn system(action: &'static str, reason: impl ToString) -> Self {
        Self::System {
            action,
            reason: without_end(&reason.to_string()).to_owned(),
        }
    }

    /// The system has a voice that did not work.
    pub fn broken_voice(reason: impl ToString) -> Self {
        let reason = reason.to_string();
        Self::NoVoice(format!(
            "{}. Try again, and restart your computer if it keeps failing",
            without_end(&reason)
        ))
    }
}

/// System messages often end in a full stop and a line break.
fn without_end(reason: &str) -> &str {
    reason.trim_end_matches(['.', '\r', '\n', ' '])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_the_system_fit_into_a_sentence() {
        for (error, text) in [
            (
                PlatformError::system("Copying", "Access is denied.\r\n"),
                "Copying failed: Access is denied. Try again, and restart your computer if it keeps failing.",
            ),
            (
                PlatformError::broken_voice("Access is denied.\r\n"),
                "Sky-Dev could not say that aloud: Access is denied. Try again, and restart your computer if it keeps failing.",
            ),
        ] {
            assert_eq!(error.to_string(), text);
        }
    }

    #[test]
    fn the_log_gets_no_names() {
        for error in [
            PlatformError::NoSuchKey('Ü'),
            PlatformError::NoSuchApp("Ana salary".into()),
            PlatformError::NoSuchWindow {
                title: "Ana salary".into(),
                open: "“Ana salary letter”".into(),
            },
        ] {
            let log = error.for_log();
            assert!(!log.contains("Ana") && !log.contains('Ü'), "{log}");
        }
        assert_eq!(
            PlatformError::ControlGone.for_log(),
            PlatformError::ControlGone.to_string()
        );
    }
}
