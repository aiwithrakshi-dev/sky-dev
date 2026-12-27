//! What the settings and the card may ask for about talking.

use std::time::Duration;

use serde::Serialize;
use sky_core::Language;
use sky_platform::speech_speed;
use sky_providers::{
    CancellationToken, Client, ModelInfo, ProviderError, ProviderId, Transcriber, VoiceInfo,
};
use sky_voice::{Attention, as_wav};
use tauri::AppHandle;
use tokio::{sync::oneshot, time::timeout};

use super::{
    ChosenVoice, Inner, VoiceSettings, change, fall_asleep, language, short_name, shortcut, speak,
    wake::{self, Ear},
    with,
};
use crate::{
    models::{Models, ModelsError, Result, Role, blocking},
    orb,
};

const LONGEST_NAME: usize = 60;
/// How long somebody has to say the name, for trying it out.
const TIME_TO_CALL: Duration = Duration::from_secs(10);
/// The microphone and the listener for the name need a moment.
const TIME_TO_OPEN: Duration = Duration::from_secs(8);
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// What the settings show about talking to Sky-Dev.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    #[serde(flatten)]
    settings: VoiceSettings,
    /// The name by itself: "Jarvis" for "Hey Jarvis".
    short_name: String,
    /// What to say to open it: "Hey Jarvis" for "Jarvis". Empty without a name.
    call: String,
    /// The talk shortcut as it is printed on a keyboard.
    shortcut_name: String,
    /// This system names a key by what the keyboard layout prints on it, and
    /// not by where it is. The settings read a press accordingly.
    keys_by_label: bool,
    /// Why the talk shortcut does not work, if it does not.
    shortcut_problem: Option<String>,
    /// Why it cannot hear its name, although it should.
    name_problem: Option<String>,
    /// Whether there is a key of ElevenLabs.
    has_key: bool,
    /// Whether it has learned how the user sounds.
    knows_me: bool,
    hearing: Hearing,
}

/// Who turns speech into text, or what is missing for that.
#[derive(Debug, Serialize)]
struct Hearing {
    by: Option<&'static str>,
    problem: Option<String>,
}

impl Hearing {
    fn of(models: &Models, language: Language) -> Self {
        match models.listener(language) {
            Ok(listener) => Self {
                by: Some(listener.name_in_a_sentence()),
                problem: None,
            },
            Err(error) => Self {
                by: None,
                problem: Some(error.to_string()),
            },
        }
    }
}

/// Listens once more, after something has not worked.
#[tauri::command]
pub async fn listen(app: AppHandle) {
    super::listen_again(&app);
}

#[tauri::command]
pub async fn voice_status(app: AppHandle) -> Result<VoiceStatus> {
    let language = language(&app);
    let (has_key, hearing) = blocking(&app, move |models| {
        Ok((
            models.has_key(ProviderId::ElevenLabs)?,
            Hearing::of(models, language),
        ))
    })
    .await?;
    let short_name = short_name(&app);
    Ok(with(&app, |inner| VoiceStatus {
        settings: inner.settings.clone(),
        short_name,
        call: wake::to_call(&inner.settings.name),
        shortcut_name: shortcut::name(&inner.settings.shortcut),
        keys_by_label: shortcut::KEYS_BY_LABEL,
        shortcut_problem: inner.shortcut_problem.clone(),
        name_problem: inner.name_problem.clone(),
        has_key,
        knows_me: inner.owner.is_some(),
        hearing,
    }))
}

/// Changes what the user has set, and saves it.
pub(super) async fn set(app: &AppHandle, set: impl FnOnce(&mut Inner)) -> Result<()> {
    let settings = change(app, |inner| {
        set(inner);
        inner.settings.clone()
    });
    blocking(app, move |models| settings.save(models)).await
}

#[tauri::command]
pub async fn set_voice_options(
    app: AppHandle,
    hears_name: bool,
    while_working: bool,
    speaks: bool,
    talks_over: bool,
    shows_asleep: bool,
) -> Result<()> {
    // They hold for what is going on right now, too.
    set(&app, |inner| {
        inner.settings.hears_name = hears_name;
        inner.settings.while_working = while_working;
        inner.settings.speaks = speaks;
        inner.settings.talks_over = talks_over;
        inner.settings.shows_asleep = shows_asleep;
        // Whoever turns it off and on wants it to be tried again.
        inner.name_failed = None;
        inner.name_problem = None;
        if !speaks {
            inner.hush();
        }
    })
    .await?;
    orb::settle(&app);
    Ok(())
}

/// Gives Sky-Dev a name. The error says what to change about it.
#[tauri::command]
pub async fn save_name(app: AppHandle, name: String) -> Result<String> {
    let typed = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if typed.chars().count() > LONGEST_NAME {
        return Err(ModelsError::Told(
            "That name is too long. Choose one of a word or two.".to_owned(),
        ));
    }
    let name = wake::callable(&typed)?;
    let own = name.clone();
    let mut hears = true;
    set(&app, |inner| {
        // Whoever gives it a first name wants to call it.
        if inner.settings.name.is_empty() {
            inner.settings.hears_name = true;
        }
        hears = inner.settings.hears_name;
        inner.settings.name = own;
        inner.name_failed = None;
        inner.name_problem = None;
        // The microphone is opened anew, and listens for the new name.
        if inner.open.is_some() || inner.opening {
            inner.close();
        }
    })
    .await?;
    let call = wake::to_call(&name);
    Ok(if !hears {
        format!(
            "Saved as “{name}”. To open it with “{call}”, also turn on “Open when I say its name”."
        )
    } else if name == typed {
        format!("Saved. From now on, say “{call}” to open it.")
    } else {
        format!(
            "Saved as “{name}”. “{typed}” alone is so short that it would open all the time. From now on, say “{name}”."
        )
    })
}

/// Sets how easily it hears its name.
#[tauri::command]
pub async fn set_ear(app: AppHandle, ear: Ear) -> Result<()> {
    set(&app, |inner| {
        inner.settings.ear = ear;
        // The microphone is opened anew, and listens in the new way.
        if inner.open.is_some() || inner.opening {
            inner.close();
        }
    })
    .await
}

/// Waits until somebody has said the name. That opens nothing: it only shows that it was
/// heard.
#[tauri::command]
pub async fn try_name(app: AppHandle) -> Result<String> {
    // It listens for its name only while it sleeps.
    fall_asleep(&app, "its name is tried out");
    let (heard, called) = oneshot::channel();
    change(&app, |inner| {
        inner.trial = Some(heard);
        inner.name_failed = None;
        inner.name_problem = None;
    });
    let result = wait_for_name(&app, called).await;
    change(&app, |inner| inner.trial = None);
    let name = with(&app, |inner| inner.settings.name.clone());
    result.map(|()| format!("It heard “{name}”."))
}

/// Waits for the microphone. The error says why it does not open.
pub(super) async fn wait_until_it_listens(app: &AppHandle) -> Result<()> {
    let opened = timeout(TIME_TO_OPEN, async {
        loop {
            let (is_open, problem) = with(app, |inner| {
                let problem = inner.view.problem.as_ref().map(|it| it.text.clone());
                let listens = inner.open.as_ref().is_some_and(|open| {
                    inner.teacher.is_none() || open.attention == Attention::All
                });
                (listens, inner.name_problem.clone().or(problem))
            });
            if let Some(problem) = problem {
                return Err(ModelsError::Told(problem));
            }
            if is_open {
                return Ok(());
            }
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    });
    opened.await.unwrap_or_else(|_| {
        Err(ModelsError::Told(
            "The microphone took too long to open. Try again.".to_owned(),
        ))
    })
}

async fn wait_for_name(app: &AppHandle, called: oneshot::Receiver<()>) -> Result<()> {
    wait_until_it_listens(app).await?;
    match timeout(TIME_TO_CALL, called).await {
        Ok(Ok(())) => Ok(()),
        // Somebody presses the button twice.
        Ok(Err(_)) => Err(ModelsError::Told("Try again.".to_owned())),
        Err(_) => Err(ModelsError::Told(
            "It did not hear its name in ten seconds. Say it a little louder and more slowly. If that does not help, choose “Easily” above, or give it another name.".to_owned(),
        )),
    }
}

async fn elevenlabs(app: &AppHandle) -> Result<Client> {
    blocking(app, |models| models.client(ProviderId::ElevenLabs)).await
}

#[tauri::command]
pub async fn list_voices(app: AppHandle) -> Result<Vec<VoiceInfo>> {
    let client = elevenlabs(&app).await?;
    client
        .voices(&CancellationToken::new())
        .await
        .map_err(explain)
}

fn explain(error: ProviderError) -> ModelsError {
    // The reason inside may quote the request, so it stays out.
    tracing::warn!(%error, "ElevenLabs did not do it");
    ModelsError::Told(error.explain(ProviderId::ElevenLabs))
}

/// "Save and test": lets the voice say a sentence, has that sentence turned back into
/// text, and lets ElevenLabs speak from then on. It also listens, unless something else
/// does already: nobody who only wants another voice sends more sound anywhere. Nothing is
/// saved if it cannot speak.
#[tauri::command]
pub async fn save_voice(app: AppHandle, id: String) -> Result<String> {
    let client = elevenlabs(&app).await?;
    let never = CancellationToken::new();
    let (language, name) = (language(&app), short_name(&app));
    super::hush(&app);

    // The user hears it. If this computer has no loudspeaker, the test is still good.
    let player = speak::player(&app)
        .await
        .inspect_err(|error| tracing::warn!(%error, "the test of a voice cannot be heard"))
        .ok();
    let mut sound = Vec::new();
    let mut take = |samples: Vec<i16>| {
        sound.extend_from_slice(&samples);
        if let Some(player) = &player {
            player.play(samples);
        }
    };
    let sentence = language.hello(&name);
    let spoken = client
        .speak(
            &id,
            language.code(),
            &sentence,
            speech_speed(),
            &mut take,
            &never,
        )
        .await
        .map_err(explain)?;
    speak::record(&app, spoken.model, spoken.usage.nanodollars(None));

    let listener = blocking(&app, move |models| Ok(models.listener(language).ok()));
    let listener = listener.await?.filter(|listener| !listener.is_elevenlabs());
    let hears = match &listener {
        Some(_) => None,
        None => Some(hears(&app, &client, language, &as_wav(&sound)).await),
    };
    let called = client.voice_name(&id, &never).await.ok().flatten();
    let voice = ChosenVoice {
        id: id.trim().to_owned(),
        name: called.unwrap_or_default(),
    };
    let whose = if voice.name.is_empty() {
        "this voice".to_owned()
    } else {
        format!("the voice “{}”", voice.name)
    };
    set(&app, |inner| inner.settings.voice = Some(voice)).await?;
    speak::forget_mouth().await;
    let speaks = format!("Sky-Dev speaks {} with {whose}", language.name());
    Ok(match (hears, listener) {
        (Some(Ok(model)), _) => {
            use_for_hearing(&app, model).await?;
            format!("It works. {speaks}, and ElevenLabs understands what you say.")
        }
        (Some(Err(error)), _) => {
            let why = explain(error);
            format!("{speaks}. ElevenLabs does not turn your speech into text yet: {why}")
        }
        (None, listener) => {
            let by = listener.map_or("nobody", |listener| listener.name_in_a_sentence());
            format!(
                "It works. {speaks}. What you say is still turned into text by {by}. You can change that under Providers & models."
            )
        }
    })
}

/// Has ElevenLabs understand what one of its voices has said. The first of its models that
/// hears is the best one.
async fn hears(
    app: &AppHandle,
    client: &Client,
    language: Language,
    wav: &[u8],
) -> std::result::Result<ModelInfo, ProviderError> {
    let never = CancellationToken::new();
    let models = client.speech_models(&never).await?;
    let model = models
        .into_iter()
        .next()
        .ok_or(ProviderError::NoSuchModel)?;
    let heard = client.transcribe(&model.id, Some(language.code()), wav, &never);
    let used = heard.await?.usage;
    speak::record(app, &model.id, used.nanodollars(None));
    Ok(model)
}

async fn use_for_hearing(app: &AppHandle, model: ModelInfo) -> Result<()> {
    blocking(app, move |models| {
        models.choose(Role::Transcriber, ProviderId::ElevenLabs, model, true)
    })
    .await?;
    super::listener_changed(app);
    Ok(())
}

/// The voice of the computer speaks again.
#[tauri::command]
pub async fn forget_voice(app: AppHandle) -> Result<()> {
    set(&app, |inner| {
        inner.settings.voice = None;
        inner.hush();
    })
    .await?;
    speak::forget_mouth().await;
    Ok(())
}

/// Makes other keys the talk shortcut. The error says why they cannot be.
#[tauri::command]
pub async fn set_talk_shortcut(app: AppHandle, shortcut: String) -> Result<()> {
    let keys = shortcut::checked(&shortcut).map_err(ModelsError::Told)?;
    shortcut::replace(&app, &keys).map_err(ModelsError::Told)?;
    set(&app, |inner| {
        inner.settings.shortcut = keys;
        inner.shortcut_problem = None;
    })
    .await
}

/// While the settings wait for new keys, the old ones must not start
/// listening.
#[tauri::command]
pub async fn hold_talk_shortcut(app: AppHandle, held: bool) {
    if held {
        shortcut::suspend(&app);
    } else {
        shortcut::resume(&app);
    }
}
