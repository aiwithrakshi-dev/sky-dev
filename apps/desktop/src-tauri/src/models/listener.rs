//! Who turns speech into text: the provider the user chose, or this computer.

use std::sync::Arc;

use sky_providers::{
    CancellationToken, Client, ProviderError, Timing, Transcriber, Transcript, Usage,
};
use sky_store::UsageRecord;
use sky_whisper::{LocalTranscriber, WhisperError};

use super::{Choice, Models, Result, Role, log_speed};

/// What this computer is called in the list of usage.
const HERE: &str = "This computer";

pub enum Listener {
    Provider {
        client: Box<Client>,
        choice: Choice,
    },
    Here {
        transcriber: LocalTranscriber,
        model: &'static str,
    },
}

impl Models {
    /// Who turns speech into text. `None` if the user has not chosen anyone.
    pub fn listener(&self) -> Result<Option<Listener>> {
        if let Some(listener) = self.listener_here()? {
            return Ok(Some(listener));
        }
        let Some(choice) = self.choice(Role::Transcriber)? else {
            return Ok(None);
        };
        let client = Box::new(self.client(choice.provider)?);
        Ok(Some(Listener::Provider { client, choice }))
    }

    /// Whether the user chose this computer.
    pub fn listens_here(&self) -> Result<bool> {
        Ok(self.settings()?.speech_here.model.is_some())
    }

    /// The same as [`listener`](Self::listener), but only this computer.
    pub(super) fn listener_here(&self) -> Result<Option<Listener>> {
        let chosen = self.settings()?.speech_here;
        let Some(id) = chosen.model else {
            return Ok(None);
        };
        sky_whisper::check()?;
        let model = self
            .whisper
            .find(&id)
            .filter(|model| self.whisper.has(model))
            .ok_or(WhisperError::NotDownloaded)?;
        Ok(Some(Listener::Here {
            transcriber: LocalTranscriber::new(Arc::clone(&self.whisper), chosen.language),
            model: model.id,
        }))
    }
}

impl Listener {
    pub async fn listen(
        &self,
        wav: &[u8],
        cancel: &CancellationToken,
    ) -> sky_providers::Result<Transcript> {
        match self {
            Self::Provider { client, choice } => {
                client.transcribe(&choice.model.id, wav, cancel).await
            }
            Self::Here { transcriber, model } => transcriber.transcribe(model, wav, cancel).await,
        }
    }

    /// Gets ready, so that the first sentence does not have to wait. If that
    /// does not work, the first sentence says why.
    pub async fn prepare(&self) {
        if let Self::Here { transcriber, model } = self
            && let Err(error) = transcriber.prepare(model).await
        {
            tracing::warn!(reason = ?error, "the speech model is not ready");
        }
    }

    /// For the log and the list of usage.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Provider { choice, .. } => choice.provider.name(),
            Self::Here { .. } => HERE,
        }
    }

    /// Says what happened and what to do next.
    pub fn explain(&self, error: &ProviderError) -> String {
        match (self, error) {
            (Self::Provider { choice, .. }, error) => error.explain(choice.provider),
            (Self::Here { .. }, ProviderError::OnDevice(reason)) => reason.clone(),
            (Self::Here { .. }, ProviderError::TimedOut) => {
                "This computer took too long to turn what you said into text. Choose a faster speech model in Settings, under Models."
                    .to_owned()
            }
            (Self::Here { .. }, _) => {
                "Sky-Dev could not turn what you said into text. Say it again.".to_owned()
            }
        }
    }

    /// What goes into the list of usage.
    pub fn used(&self, task: &str, usage: Usage) -> UsageRecord {
        let (model, nanodollars) = match self {
            Self::Provider { choice, .. } => (
                choice.model.id.clone(),
                usage.nanodollars(choice.model.price),
            ),
            // The electricity is not counted.
            Self::Here { model, .. } => ((*model).to_owned(), Some(0)),
        };
        UsageRecord {
            task: task.to_owned(),
            task_id: None,
            provider: self.name().to_owned(),
            model,
            input_tokens: usage.total_input(),
            output_tokens: usage.output,
            nanodollars,
        }
    }

    pub fn log_speed(&self, what: &str, timing: Timing) {
        match self {
            Self::Provider { choice, .. } => choice.log_speed(what, timing),
            Self::Here { model, .. } => log_speed(what, HERE, model, timing),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sky_providers::ProviderId;
    use sky_whisper::Whisper;

    use super::*;

    fn here() -> Listener {
        Listener::Here {
            transcriber: LocalTranscriber::new(Arc::new(Whisper::new(PathBuf::new())), None),
            model: "base",
        }
    }

    fn provider() -> Listener {
        Listener::Provider {
            client: Box::new(
                Client::new(ProviderId::OpenAi, Some("sk-test".into()), None).unwrap(),
            ),
            choice: Choice {
                provider: ProviderId::OpenAi,
                model: sky_providers::ModelInfo {
                    id: "hears".to_owned(),
                    name: "Hears".to_owned(),
                    vision: None,
                    tools: None,
                    audio: Some(true),
                    price: None,
                },
                tested: false,
            },
        }
    }

    #[test]
    fn listening_here_is_free_and_that_is_known() {
        let used = here().used("Voice", Usage::default());
        assert_eq!(
            (&*used.provider, &*used.model, used.nanodollars),
            ("This computer", "base", Some(0))
        );
        // Without a price, nobody claims that it was free.
        let used = provider().used("Voice", Usage::default());
        assert_eq!(
            (&*used.provider, &*used.model, used.nanodollars),
            ("OpenAI", "hears", None)
        );
    }

    #[test]
    fn a_problem_is_explained_by_whoever_had_it() {
        let slow = ProviderError::TimedOut;
        assert!(here().explain(&slow).contains("faster speech model"));
        assert!(provider().explain(&slow).contains("OpenAI"));
        let damaged = ProviderError::from(WhisperError::Damaged);
        assert_eq!(here().explain(&damaged), WhisperError::Damaged.to_string());
    }
}
