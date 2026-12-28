//! Who turns speech into text: the provider the user chose, or this computer.

use std::sync::Arc;

use sky_core::Language;
use sky_providers::{
    CancellationToken, Client, ProviderError, ProviderId, Timing, Transcriber, Transcript, Usage,
    best_hearing_model,
};
use sky_store::UsageRecord;
use sky_whisper::{LocalTranscriber, WhisperError};

use super::{Choice, Models, ModelsError, Result, Role, log_speed};

/// What this computer is called in the list of usage.
const HERE: &str = "This computer";
const NOBODY: &str = "Nothing turns what you say into text yet. Paste a key of ElevenLabs in Settings, under Name & voice, or choose a model under Providers & models.";
/// The models that a computer runs by itself get nearly every word of Kannada wrong, and
/// the smaller ones of Hindi too: 100 of 100 words in the test that Whisper's authors
/// published. The largest gets 38 of 100 wrong.
const BEST_HERE: &str = "small";
const NOT_KANNADA: &str = "The speech models for this computer do not know Kannada well enough. Paste a key of ElevenLabs in Settings, under Name & voice, or choose a Transcriber under Providers & models.";
const NOT_THIS_HINDI: &str = "Only the largest speech model for this computer knows enough Hindi. Choose that one in Settings, under Providers & models, or paste a key of ElevenLabs under Name & voice.";

pub enum Listener {
    Provider {
        client: Arc<Client>,
        choice: Choice,
    },
    Here {
        transcriber: LocalTranscriber,
        model: &'static str,
    },
}

impl Models {
    /// Who turns speech in this language into text. The error says what is missing.
    pub fn listener(&self, language: Language) -> Result<Listener> {
        if let Some(listener) = self.listener_here()? {
            let is_best = matches!(
                listener,
                Listener::Here {
                    model: BEST_HERE,
                    ..
                }
            );
            let missing = match language {
                Language::Kannada => Some(NOT_KANNADA),
                Language::Hindi if !is_best => Some(NOT_THIS_HINDI),
                Language::Hindi | Language::English => None,
            };
            return missing.map_or(Ok(listener), |missing| {
                Err(ModelsError::Told(missing.to_owned()))
            });
        }
        let choice = match self.choice(Role::Transcriber)? {
            Some(choice) => choice,
            // Nobody was chosen, neither this computer nor a provider. A key of ElevenLabs is
            // only there because the user has pasted it.
            None if self.has_key(ProviderId::ElevenLabs)? => Choice {
                provider: ProviderId::ElevenLabs,
                model: best_hearing_model(),
                tested: false,
            },
            None => return Err(ModelsError::Told(NOBODY.to_owned())),
        };
        let client = Arc::new(self.client(choice.provider)?);
        Ok(Listener::Provider { client, choice })
    }

    /// Whether the user chose this computer.
    pub fn listens_here(&self) -> Result<bool> {
        Ok(self.settings()?.speech_here.model.is_some())
    }

    /// This computer, if the user chose it.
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
            transcriber: LocalTranscriber::new(Arc::clone(&self.whisper)),
            model: model.id,
        }))
    }
}

impl Listener {
    pub async fn listen(
        &self,
        wav: &[u8],
        language: Language,
        cancel: &CancellationToken,
    ) -> sky_providers::Result<Transcript> {
        let language = Some(language.code());
        match self {
            Self::Provider { client, choice } => {
                let model = &choice.model.id;
                client.transcribe(model, language, wav, cancel).await
            }
            Self::Here { transcriber, model } => {
                transcriber.transcribe(model, language, wav, cancel).await
            }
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

    /// Whoever can turn speech into text while somebody is still speaking.
    pub fn live(&self) -> Option<Arc<Client>> {
        match self {
            Self::Provider { client, .. } if self.is_elevenlabs() => Some(Arc::clone(client)),
            _ => None,
        }
    }

    pub const fn is_here(&self) -> bool {
        matches!(self, Self::Here { .. })
    }

    pub const fn is_elevenlabs(&self) -> bool {
        matches!(self, Self::Provider { choice, .. } if matches!(choice.provider, ProviderId::ElevenLabs))
    }

    /// For the log and the list of usage.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Provider { choice, .. } => choice.provider.name(),
            Self::Here { .. } => HERE,
        }
    }

    /// The same in the middle of a sentence.
    pub const fn name_in_a_sentence(&self) -> &'static str {
        match self {
            Self::Provider { .. } => self.name(),
            Self::Here { .. } => "this computer",
        }
    }

    /// Says what happened and what to do next.
    pub fn explain(&self, error: &ProviderError) -> String {
        match (self, error) {
            (Self::Provider { choice, .. }, error) => error.explain(choice.provider),
            (Self::Here { .. }, ProviderError::OnDevice(reason)) => reason.clone(),
            (Self::Here { .. }, ProviderError::TimedOut) => {
                "This computer took too long to turn what you said into text. Choose a faster speech model in Settings, under Providers & models."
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
            transcriber: LocalTranscriber::new(Arc::new(Whisper::new(PathBuf::new()))),
            model: "base",
        }
    }

    fn provider() -> Listener {
        Listener::Provider {
            client: Arc::new(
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
