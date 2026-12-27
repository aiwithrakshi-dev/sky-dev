//! What the card may ask for.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use sky_core::is_a_bare_secret;
use tauri::{AppHandle, Manager, WebviewWindow};

use super::{
    Current, Told, give_keyboard_back, is_writing, marks, nothing_is_written,
    person::Answer,
    ready, talk,
    view::{self, View},
};
use crate::{
    keyboard,
    models::{ModelsError, Role, blocking},
    preferences::Preferences,
    update,
    voice::{self, VoiceView},
};

const LONGEST_REQUEST: usize = 4000;
pub(super) const NO_REQUEST: &str = "That looks like a password or a code, so Sky-Dev does not take it. If it is something else, say what to do with it.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelStatus {
    /// What it is called: "Jarvis" for "Hey Jarvis".
    name: String,
    task: View,
    /// What is missing before the first task, in words for the user.
    missing: Option<String>,
    /// Who gets what Sky-Dev sees.
    receivers: Vec<&'static str>,
    /// Whose model plans the steps.
    planner: Option<&'static str>,
    /// Which provider gets what the user says, if it is one.
    speech: Option<&'static str>,
    /// This computer turns speech into text, so nobody gets it.
    speech_here: bool,
    /// Which provider gets the text of what Sky-Dev says aloud, if it is one.
    voice_by: Option<&'static str>,
    /// Whether Sky-Dev listens, and what it made of what it heard.
    voice: VoiceView,
    /// The keys that are held down to talk.
    shortcut: String,
    /// A newer version that the card offers.
    update: Option<String>,
    #[serde(flatten)]
    preferences: Preferences,
}

#[tauri::command]
pub async fn panel_status(app: AppHandle) -> Result<PanelStatus, ModelsError> {
    let task = view::read(&app, View::clone);
    let (voice, shortcut) = (voice::view(&app), voice::shortcut(&app));
    let name = voice::short_name(&app);
    let (update, voice_by) = (update::offered(&app), voice::speaks_with(&app));
    blocking(&app, move |models| {
        let (missing, receivers) = match ready(models) {
            Err(ModelsError::Told(missing)) => (Some(missing), Vec::new()),
            Err(error) => return Err(error),
            Ok(ready) => {
                let providers = ready.providers();
                (None, providers.iter().map(|id| id.name()).collect())
            }
        };
        let speech_here = models.listens_here()?;
        let transcriber = if speech_here {
            None
        } else {
            models.choice(Role::Transcriber)?
        };
        Ok(PanelStatus {
            name,
            task,
            missing,
            receivers,
            planner: models
                .choice(Role::Planner)?
                .map(|choice| choice.provider.name()),
            speech: transcriber.map(|choice| choice.provider.name()),
            speech_here,
            voice_by,
            voice,
            shortcut,
            update,
            preferences: Preferences::load(models)?,
        })
    })
    .await
}

/// The user pressed Allow. It is asked once, and covers seeing the screen,
/// hearing the user, sending both to the chosen providers, and using the
/// mouse and keyboard.
#[tauri::command]
pub async fn agree(app: AppHandle) -> Result<(), ModelsError> {
    blocking(&app, Preferences::agree).await?;
    // It is open, and now it may listen.
    voice::listen_again(&app);
    Ok(())
}

/// Something that was typed while no task runs. It is answered, or a task begins, the
/// way that is chosen in the settings.
#[tauri::command]
pub async fn start_task(app: AppHandle, text: String) -> Result<(), ModelsError> {
    nothing_is_written();
    talk::begin(&app, Told::typed(text))
}

/// Changes the running task, or answers its question.
#[tauri::command]
pub async fn tell_task(app: AppHandle, text: String) -> Result<(), ModelsError> {
    nothing_is_written();
    super::tell(&app, &Told::typed(text))
}

/// The buttons below a question or a request for permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Button {
    No,
    Yes,
    /// "I have done it"
    Done,
    /// "It is no password or code". Now it can be answered.
    NoSecret,
}

#[tauri::command]
pub async fn answer(app: AppHandle, id: u64, button: Button) {
    press(&app, id, button);
}

/// Does what a button does. Somebody may also have said it.
pub(super) fn press(app: &AppHandle, id: u64, button: Button) {
    let Some(task) = app.state::<Current>().task() else {
        return;
    };
    let mut answer = match button {
        Button::No => Answer::No,
        Button::Yes => Answer::Yes,
        Button::Done => Answer::Done,
        Button::NoSecret => {
            view::update(app, |view| view.is_no_secret(id));
            return;
        }
    };
    view::update(app, |view| match answer {
        Answer::Yes => view.add_yes_or_no("Yes."),
        // The button says "Skip" then.
        Answer::No if view.is_asking() => answer = Answer::Skipped,
        Answer::No => view.add_yes_or_no("No."),
        Answer::Done | Answer::Skipped | Answer::Words(_) => {}
    });
    // First, because the next step may be shown at once.
    task.resume(app);
    task.person.receive(id, answer);
}

/// While the user types what to change, nothing happens behind their back.
#[tauri::command]
pub async fn pause_task(app: AppHandle) {
    super::pause(&app);
}

/// The button for a step of a guide that Sky-Dev has not noticed.
#[tauri::command]
pub async fn did_it(app: AppHandle) {
    super::did_it(&app, Instant::now());
}

#[tauri::command]
pub async fn show_again(app: AppHandle) {
    super::show_again(&app);
}

#[tauri::command]
pub async fn need_help(app: AppHandle) {
    super::need_help(&app);
}

/// The user would rather have it done than be shown how.
#[tauri::command]
pub async fn do_it_for_me(app: AppHandle) -> Result<(), ModelsError> {
    super::do_it(&app, false).await
}

/// Takes everything off the screen that Sky-Dev has drawn.
#[tauri::command]
pub async fn clear_marks(app: AppHandle, window: WebviewWindow) {
    let ours = keyboard::before_the_click();
    marks::clear(&app);
    if marks::is_button(&window) {
        keyboard::goes_back(&app, ours).await;
    } else if !is_writing() && view::read(&app, View::is_their_turn) {
        // They have used the card, and their next key is for the step.
        give_keyboard_back(&app).await;
    }
}

/// The same for something that begins a task.
pub(super) fn checked_request(text: &str) -> Result<String, ModelsError> {
    let text = checked(text)?;
    if is_a_bare_secret(&text) {
        return Err(ModelsError::Told(NO_REQUEST.to_owned()));
    }
    Ok(text)
}

pub(super) fn checked(text: &str) -> Result<String, ModelsError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ModelsError::Told("Say what you want done.".to_owned()));
    }
    if text.chars().count() > LONGEST_REQUEST {
        return Err(ModelsError::Told(format!(
            "That is too long. Use at most {LONGEST_REQUEST} characters."
        )));
    }
    Ok(text.to_owned())
}
