use std::io;

use sky_providers::ProviderError;

/// Why speech is not turned into text on this computer. Each one says what to
/// do next.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WhisperError {
    #[error(
        "Sky-Dev cannot turn speech into text by itself on this kind of computer yet. Choose a Transcriber model from a provider instead."
    )]
    WrongSystem,
    #[error(
        "This computer's processor cannot run speech models, because it has no AVX2. Choose a Transcriber model from a provider instead."
    )]
    Processor,
    #[error(
        "The speech model is not on this computer. Download it in Settings, under Providers & models."
    )]
    NotDownloaded,
    #[error(
        "The speech model on this computer was damaged, so Sky-Dev deleted it. Download it again in Settings, under Providers & models."
    )]
    Damaged,
    #[error(
        "The speech model did not work. Try again. If it keeps failing, choose another one in Settings, under Providers & models."
    )]
    Broken,
    #[error("Another speech model is being downloaded. Wait until it is done, or cancel it.")]
    Busy,
    #[error(
        "Sky-Dev could not reach huggingface.co, where the speech models come from. Check your internet connection, then try again."
    )]
    Unreachable,
    #[error("huggingface.co did not hand out the speech model (error {0}). Try again later.")]
    Refused(u16),
    #[error(
        "The download stopped before it was complete. Check your internet connection, then download it again. It continues where it stopped."
    )]
    Interrupted,
    #[error(
        "What arrived is not the speech model Sky-Dev expects, so it was deleted. Try again. If this happens again, something on your network changes what you download."
    )]
    WrongFile,
    #[error(
        "There is not enough room on your disk for the speech model. Make room, then try again."
    )]
    DiskFull,
    #[error(
        "Sky-Dev could not use the folder where it keeps speech models ({0}). Restart your computer, then try again."
    )]
    Disk(String),
    #[error("Stopped.")]
    Cancelled,
}

impl WhisperError {
    /// What went wrong with a file. The path in it would name the user.
    pub(crate) fn disk(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::DiskFull,
            kind => Self::Disk(kind.to_string()),
        }
    }
}

impl From<WhisperError> for ProviderError {
    fn from(error: WhisperError) -> Self {
        match error {
            WhisperError::Cancelled => Self::Cancelled,
            error => Self::OnDevice(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use sky_providers::ProviderId;

    use super::*;

    #[test]
    fn a_full_disk_is_named() {
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded] {
            assert_eq!(
                WhisperError::disk(&io::Error::from(kind)),
                WhisperError::DiskFull
            );
        }
        let error = WhisperError::disk(&io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(error.to_string().contains("permission denied"));
    }

    #[test]
    fn the_user_reads_the_reason_and_no_provider_is_blamed() {
        let error = ProviderError::from(WhisperError::Damaged);
        for provider in ProviderId::ALL {
            assert_eq!(
                error.explain(provider),
                WhisperError::Damaged.to_string(),
                "{}",
                provider.name()
            );
        }
        assert_eq!(
            ProviderError::from(WhisperError::Cancelled),
            ProviderError::Cancelled
        );
    }
}
