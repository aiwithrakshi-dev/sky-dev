/// Why Sky-Dev cannot listen. Each one says what to do next.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VoiceError {
    #[error(
        "No microphone was found. Connect one, or choose it as the input device in your sound settings, then try again."
    )]
    NoMicrophone,
    #[error(
        "The system does not let Sky-Dev use the microphone. Allow it in the privacy settings of your system, then try again."
    )]
    NotAllowed,
    #[error(
        "Another app is using the microphone and keeps Sky-Dev out. Close that app, then try again."
    )]
    Busy,
    #[error(
        "The microphone stopped working. Check that it is still connected, then turn listening on again."
    )]
    Lost,
    #[error(
        "Sky-Dev cannot use this microphone ({0}). Choose another input device in your sound settings."
    )]
    Unsupported(String),
    #[error(
        "The microphone did not answer. Unplug it and plug it in again, or restart your computer."
    )]
    NoAnswer,
}
