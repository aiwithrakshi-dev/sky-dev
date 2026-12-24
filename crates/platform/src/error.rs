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
        "The system refused Sky-Dev's mouse or keyboard input. The window in front may belong to an app that runs as administrator."
    )]
    InputRefused,
    #[error("There is no key for “{0}” on this keyboard layout. Type it as text instead.")]
    NoSuchKey(char),
    #[error("{action} failed: {reason}. Try again, and restart your computer if it keeps failing.")]
    System {
        action: &'static str,
        reason: String,
    },
}

impl PlatformError {
    pub fn system(action: &'static str, reason: impl ToString) -> Self {
        // System messages often end in a full stop and a line break.
        let reason = reason.to_string();
        Self::System {
            action,
            reason: reason.trim_end_matches(['.', '\r', '\n', ' ']).to_owned(),
        }
    }
}
