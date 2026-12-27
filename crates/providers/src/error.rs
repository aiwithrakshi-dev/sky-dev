use std::time::Duration;

use crate::ProviderId;

/// What a key can be allowed to do, one by one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Speak,
    Hear,
    /// Knowing the voices in the account.
    Voices,
}

impl Permission {
    /// What ElevenLabs calls it on the page where it is given to a key.
    const fn name(self) -> &'static str {
        match self {
            Self::Speak => "Text to Speech",
            Self::Hear => "Speech to Text",
            Self::Voices => "Voices",
        }
    }
}

/// Why there is no reply. For logs; [`explain`](Self::explain) is for people.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("the key was refused")]
    BadKey,
    #[error("no credit, or a spending limit was reached")]
    NoCredit,
    #[error("rate limited")]
    RateLimited { wait: Option<Duration> },
    #[error("the provider is overloaded or broken")]
    Overloaded,
    #[error("the model does not exist or is not available to this key")]
    NoSuchModel,
    #[error("the key may not do this")]
    NotAllowed,
    /// The key is good, and nothing else is wrong.
    #[error("the key lacks the permission {0:?}")]
    KeyMayNot(Permission),
    #[error("the voice does not exist or is not available to this account")]
    NoSuchVoice,
    #[error("only for accounts that pay")]
    NeedsPaidPlan,
    #[error("blocked for unusual activity")]
    Blocked,
    #[error("the request was too large")]
    TooLarge,
    #[error("the model declined to answer")]
    Declined,
    #[error("the provider rejected the request")]
    Rejected(String),
    #[error("could not connect")]
    Unreachable,
    #[error("the provider stopped responding")]
    TimedOut,
    #[error("the connection ended before the reply was complete")]
    Interrupted,
    #[error("the reply could not be understood")]
    Unreadable,
    #[error("the address is not usable")]
    BadAddress(&'static str),
    #[error("speech-to-text is not offered here")]
    NoSpeech,
    /// Says what to do next.
    #[error("could not speak")]
    NoVoice(String),
    /// There is no provider: this computer did it itself. Says what to do next.
    #[error("speech-to-text on this computer did not work")]
    OnDevice(String),
    #[error("cancelled")]
    Cancelled,
}

impl ProviderError {
    /// Says what happened and what to do next.
    #[must_use]
    pub fn explain(&self, provider: ProviderId) -> String {
        let name = provider.name();
        let local = provider == ProviderId::Compatible;
        // It speaks with whatever model works, so there is none to choose.
        let speaks = provider == ProviderId::ElevenLabs;
        match self {
            Self::BadKey => format!(
                "{name} did not accept this key. Copy the key again from {name}, or create a new one."
            ),
            Self::NoCredit => format!(
                "Your {name} account has no credit left, or reached a spending limit. Add credit or raise the limit on {name}'s website."
            ),
            Self::RateLimited { wait: Some(wait) } => format!(
                "{name} is receiving too many requests from your account. Try again in {}.",
                in_words(*wait)
            ),
            Self::RateLimited { wait: None } => format!(
                "{name} is receiving too many requests from your account. Wait a minute, then try again."
            ),
            Self::Overloaded if speaks => {
                format!("{name} is having problems right now. Try again in a few minutes.")
            }
            Self::Overloaded => format!(
                "{name} is having problems right now. Try again in a few minutes, or choose another model."
            ),
            Self::NoSuchModel => format!(
                "{name} does not offer this model to your account. Choose another model from the list."
            ),
            Self::NotAllowed => format!(
                "{name} does not allow this key to do that. Check the key's permissions and your region on {name}'s website."
            ),
            Self::KeyMayNot(permission) => format!(
                "Your {name} key works, but it may not do this. Open the key on {name}'s website, allow “{}”, then try again.",
                permission.name()
            ),
            Self::NoSuchVoice => format!(
                "{name} has no voice with this ID that your account can use. Copy the voice ID again, or choose one of your voices in Settings, under Name & voice."
            ),
            Self::NeedsPaidPlan => format!(
                "This voice needs a paid {name} plan. Choose a voice that you made yourself, or change your plan on {name}'s website."
            ),
            Self::Blocked => format!(
                "{name} blocked your account's free use because of unusual activity. A VPN often causes this. Turn it off, then try again, or change to a paid plan on {name}'s website."
            ),
            Self::TooLarge if speaks => {
                format!("That was too long for {name}. Try again with something shorter.")
            }
            Self::TooLarge => {
                "The request was too large for this model. Start a new task, or choose a model with a larger context."
                    .to_owned()
            }
            Self::Declined => {
                "The model declined this request. Rephrase it, or choose another model.".to_owned()
            }
            Self::Rejected(reason) if speaks && reason.is_empty() => format!(
                "{name} rejected the request without giving a reason. Check the voice and your plan on {name}'s website, then try again."
            ),
            Self::Rejected(reason) if speaks => format!(
                "{name} rejected the request: “{reason}”. Check the voice and your plan on {name}'s website, then try again."
            ),
            Self::Rejected(reason) if reason.is_empty() => format!(
                "{name} rejected the request without giving a reason. Try once more. If it happens again, choose another model."
            ),
            Self::Rejected(reason) => format!(
                "{name} rejected the request: “{reason}”. Try once more. If it happens again, choose another model."
            ),
            Self::Unreachable if local => {
                "Nothing answered at that address. Start your server, such as Ollama or LM Studio, then try again."
                    .to_owned()
            }
            Self::Unreachable => format!(
                "Sky-Dev could not reach {name}. Check your internet connection, then try again."
            ),
            Self::TimedOut => format!("{name} stopped responding. Try again in a moment."),
            Self::Interrupted => {
                format!("The connection to {name} was lost before the reply was complete. Try again.")
            }
            Self::Unreadable if local => {
                "That address answered, but not in OpenAI's format. Check that it ends in /v1."
                    .to_owned()
            }
            Self::Unreadable if speaks => {
                format!("{name} sent a reply Sky-Dev does not understand. Try again in a moment.")
            }
            Self::Unreadable => format!(
                "{name} sent a reply Sky-Dev does not understand. Try again, or choose another model."
            ),
            Self::NoSpeech if local => {
                "Your server did not take the speech. It has to offer OpenAI's audio/transcriptions address, and the model has to be one for speech-to-text. Choose another Transcriber model in Settings."
                    .to_owned()
            }
            Self::NoSpeech => format!(
                "{name} does not offer speech-to-text. Choose a Transcriber model from another provider in Settings."
            ),
            Self::BadAddress(problem) => (*problem).to_owned(),
            Self::NoVoice(problem) | Self::OnDevice(problem) => problem.clone(),
            Self::Cancelled => "Stopped.".to_owned(),
        }
    }

    /// Whether sending the same request again can help.
    pub(crate) fn is_temporary(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Overloaded | Self::Unreachable | Self::TimedOut
        )
    }
}

fn in_words(wait: Duration) -> String {
    let seconds = wait.as_secs().max(1);
    match (seconds, seconds.div_ceil(60)) {
        (1, _) => "1 second".to_owned(),
        (..60, _) => format!("{seconds} seconds"),
        (_, 1) => "1 minute".to_owned(),
        (_, minutes @ ..60) => format!("{minutes} minutes"),
        (_, minutes) => format!("about {} hours", minutes.div_ceil(60)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_times_are_readable() {
        for (seconds, words) in [
            (0, "1 second"),
            (30, "30 seconds"),
            (60, "1 minute"),
            (61, "2 minutes"),
            (7200, "about 2 hours"),
        ] {
            assert_eq!(in_words(Duration::from_secs(seconds)), words);
        }
    }

    #[test]
    fn a_missing_local_server_is_explained_differently() {
        let error = ProviderError::Unreachable;
        assert!(error.explain(ProviderId::Compatible).contains("Ollama"));
        assert!(error.explain(ProviderId::OpenAi).contains("internet"));
    }

    /// Nobody chooses the model that speaks.
    #[test]
    fn a_voice_is_never_told_to_choose_another_model() {
        for error in [
            ProviderError::KeyMayNot(Permission::Speak),
            ProviderError::NoSuchVoice,
            ProviderError::NeedsPaidPlan,
            ProviderError::Blocked,
            ProviderError::NoCredit,
            ProviderError::Overloaded,
            ProviderError::TooLarge,
            ProviderError::Rejected(String::new()),
            ProviderError::Rejected("odd".to_owned()),
            ProviderError::Unreadable,
        ] {
            let words = error.explain(ProviderId::ElevenLabs);
            assert!(words.contains("ElevenLabs"), "{words}");
            assert!(!words.contains("model"), "{words}");
        }
        let lacks = ProviderError::KeyMayNot(Permission::Hear);
        let words = lacks.explain(ProviderId::ElevenLabs);
        assert!(words.contains("“Speech to Text”"), "{words}");
    }
}
