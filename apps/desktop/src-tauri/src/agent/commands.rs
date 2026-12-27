//! What the panel may ask for.

use std::{sync::atomic::Ordering, time::Instant};

use serde::{Deserialize, Serialize};
use sky_core::is_a_bare_secret;
use tauri::{AppHandle, Manager, WebviewWindow};

use super::{
    Current, IS_WRITING, Told, give_keyboard_back, marks, nothing_is_written,
    person::Answer,
    ready,
    view::{self, View},
};
use crate::{
    models::{ModelsError, Role, blocking},
    preferences::{ModeName, Preferences},
    update,
    voice::{self, VoiceView},
};

const LONGEST_REQUEST: usize = 4000;
const NO_REQUEST: &str = "That looks like a password or a code, so Sky-Dev does not take it. If it is something else, say what to do with it.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelStatus {
    task: View,
    /// What is missing before the first task, in words for the user.
    missing: Option<String>,
    /// Who gets what Sky-Dev sees.
    receivers: Vec<&'static str>,
    /// Which provider gets what the user says, if it is one.
    speech: Option<&'static str>,
    /// This computer turns speech into text, so nobody gets it.
    speech_here: bool,
    /// Whether Sky-Dev listens, and what it made of what it heard.
    voice: VoiceView,
    /// The keys that are held down to talk.
    shortcut: String,
    /// A newer version that the bar offers.
    update: Option<String>,
    #[serde(flatten)]
    preferences: Preferences,
}

#[tauri::command]
pub async fn panel_status(app: AppHandle) -> Result<PanelStatus, ModelsError> {
    let task = view::read(&app, View::clone);
    let (voice, shortcut) = (voice::view(&app), voice::shortcut(&app));
    let update = update::offered(&app);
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
            task,
            missing,
            receivers,
            speech: transcriber.map(|choice| choice.provider.name()),
            speech_here,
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
    // The bar is open, and now it may listen.
    voice::pill_opened(&app);
    Ok(())
}

/// Whoever asks to be shown something is guided, whichever mode is chosen.
#[tauri::command]
pub async fn start_task(app: AppHandle, text: String, mode: ModeName) -> Result<(), ModelsError> {
    nothing_is_written();
    let text = checked_request(&text)?;
    blocking(&app, move |models| Preferences::choose(models, mode)).await?;
    let mode = voice::mode_for(&text, mode);
    super::start(&app, Told::typed(text), mode).await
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
    let Some(task) = app.state::<Current>().task() else {
        return;
    };
    let mut answer = match button {
        Button::No => Answer::No,
        Button::Yes => Answer::Yes,
        Button::Done => Answer::Done,
        Button::NoSecret => {
            view::update(&app, |view| view.is_no_secret(id));
            return;
        }
    };
    view::update(&app, |view| match answer {
        Answer::Yes => view.add_yes_or_no("Yes."),
        // The button says "Skip" then.
        Answer::No if view.is_asking() => answer = Answer::Skipped,
        Answer::No => view.add_yes_or_no("No."),
        Answer::Done | Answer::Skipped | Answer::Words(_) => {}
    });
    // First, because the next step may be shown at once.
    task.resume(&app);
    task.person.receive(id, answer);
}

#[tauri::command]
pub async fn continue_task(app: AppHandle) {
    if let Some(task) = app.state::<Current>().task() {
        task.resume(&app);
    }
}

/// Until the user presses Play. What is said until then is not for Sky-Dev:
/// somebody may have called. Whoever pauses by voice can also go on by voice.
#[tauri::command]
pub async fn pause_task(app: AppHandle) {
    if let Some(task) = app.state::<Current>().task() {
        task.pause(&app);
        voice::task_paused(&app);
    }
}

#[tauri::command]
pub async fn stop_task(app: AppHandle) {
    super::stop(&app);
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
    super::do_it(&app).await
}

/// Takes everything off the screen that Sky-Dev has drawn.
#[tauri::command]
pub async fn clear_marks(app: AppHandle, window: WebviewWindow) {
    marks::clear(&app);
    // The next key is for the app that the user works in, unless they are in the
    // middle of a sentence to us. A Mac brings Sky-Dev to the front even for a
    // click on a window that cannot have the keyboard.
    let is_writing = IS_WRITING.load(Ordering::Relaxed);
    if !is_writing && (marks::is_button(&window) || view::read(&app, View::is_their_turn)) {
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
