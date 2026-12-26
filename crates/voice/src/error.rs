/// Why Sky-Dev cannot listen or speak. Each one says what to do next.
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
    #[error(
        "No loudspeakers were found. Connect some, or choose them as the output device in your sound settings, then try again."
    )]
    NoSpeakers,
    #[error(
        "Another app is using the loudspeakers and keeps Sky-Dev out. Close that app, then try again."
    )]
    SpeakersBusy,
    #[error(
        "The loudspeakers stopped working. Check that they are still connected, then try again."
    )]
    SpeakersLost,
    #[error(
        "Sky-Dev cannot use these loudspeakers ({0}). Choose another output device in your sound settings."
    )]
    UnsupportedSpeakers(String),
    #[error(
        "The loudspeakers did not answer. Unplug them and plug them in again, or restart your computer."
    )]
    SpeakersNoAnswer,
}
