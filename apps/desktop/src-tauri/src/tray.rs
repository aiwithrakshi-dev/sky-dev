//! The tray icon (menu bar on macOS) and its menu, and the one of the agent.

use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use tauri::{
    AppHandle, Manager, Wry,
    image::Image,
    menu::{CheckMenuItem, Menu, MenuBuilder, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};
use tokio::{sync::oneshot, time::sleep};

use crate::{
    agent, keyboard, menu,
    models::Models,
    panel,
    preferences::{self, ModeName, Preferences},
    settings_window, update,
    voice::{self, Woken},
};

/// How often something was chosen in one of the two menus.
static CHOSEN: AtomicU32 = AtomicU32::new(0);

const ID: &str = "main";
const TRIES: u32 = 30;
const TRY_AGAIN: Duration = Duration::from_secs(2);
/// In the menu of the system, the ways of working have these ids.
const MODES: [(&str, &str, ModeName); 4] = [
    ("mode-preview", "Preview: only plans", ModeName::Preview),
    (
        "mode-background",
        "Background: works inside the app",
        ModeName::Background,
    ),
    (
        "mode-control",
        "Control: uses your mouse and keyboard",
        ModeName::Control,
    ),
    ("mode-guide", "Guide: shows you how", ModeName::Guide),
];
const PRIVATE: &str = "private";
const IS_MACOS: bool = cfg!(target_os = "macos");

// macOS recolours a black template image to suit the menu bar.
#[cfg(target_os = "macos")]
const ICON: Image<'_> = tauri::include_image!("icons/tray-template.png");
#[cfg(not(target_os = "macos"))]
const ICON: Image<'_> = tauri::include_image!("icons/32x32.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    /// Opens the agent, which then listens.
    Wake,
    /// The same, with a line to type in.
    Type,
    Pause,
    GoOn,
    StopTask,
    ClearMarks,
    /// Only there if there is a newer version.
    Update,
    OpenSettings,
    /// Closes the agent.
    Sleep,
    Quit,
}

impl TrayCommand {
    const ALL: [Self; 10] = [
        Self::Wake,
        Self::Type,
        Self::Pause,
        Self::GoOn,
        Self::StopTask,
        Self::ClearMarks,
        Self::Update,
        Self::OpenSettings,
        Self::Sleep,
        Self::Quit,
    ];

    const fn id(self) -> &'static str {
        match self {
            Self::Wake => "wake",
            Self::Type => "type",
            Self::Pause => "pause",
            Self::GoOn => "go-on",
            Self::StopTask => "stop-task",
            Self::ClearMarks => "clear-marks",
            Self::Update => "update",
            Self::OpenSettings => "open-settings",
            Self::Sleep => "sleep",
            Self::Quit => "quit",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Wake => "Open",
            Self::Type => "Type…",
            Self::Pause => "Pause the task",
            Self::GoOn => "Go on with the task",
            Self::StopTask => "Stop the task",
            Self::ClearMarks => "Clear marks",
            Self::Update => "Update Sky-Dev…",
            Self::OpenSettings => "Settings…",
            Self::Sleep => "Close",
            Self::Quit => "Quit Sky-Dev",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }

    /// Whether the next key is for what it opens, and not for the app that the user is in.
    const fn takes_the_keyboard(self) -> bool {
        matches!(self, Self::Type | Self::OpenSettings | Self::Quit)
    }

    pub fn run(self, app: &AppHandle) {
        CHOSEN.fetch_add(1, Ordering::Relaxed);
        match self {
            Self::Wake => voice::wake(app, Woken::ByHand),
            Self::Type => panel::show_to_type(app),
            Self::Pause => agent::pause(app),
            Self::GoOn => agent::resume(app),
            Self::StopTask => agent::stop(app),
            Self::ClearMarks => agent::marks::clear(app),
            Self::Update => update::offer_now(app),
            Self::OpenSettings => settings_window::show(app),
            Self::Sleep => voice::go_to_sleep(app),
            Self::Quit => app.exit(0),
        }
        // Windows gives the keyboard to a hidden window of ours for as long as the menu is
        // open, and leaves it there.
        if !IS_MACOS && !self.takes_the_keyboard() {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { panel::pass_on_the_keyboard(&app).await });
        }
    }
}

/// Goes up with everything that is chosen in a menu.
pub fn times_chosen() -> u32 {
    CHOSEN.load(Ordering::Relaxed)
}

/// Adds the tray icon.
///
/// # Errors
///
/// Returns an error if the operating system refuses the icon or its menu.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut icon = TrayIconBuilder::with_id(ID)
        .icon_templated(ICON)
        .tooltip("Sky-Dev");
    // Windows has its own window for it, see menu.rs.
    if !menu::is_our_own() {
        icon = icon.menu(&menu(app)?);
    }
    icon // A left click opens the menu on macOS and the agent on Windows,
        // which is what people expect on each.
        .show_menu_on_left_click(IS_MACOS)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if let Some(command) = TrayCommand::from_id(id) {
                command.run(app);
            } else {
                switch(app, id);
            }
        })
        .on_tray_icon_event(on_click)
        .build(app)?;
    Ok(())
}

/// Right after a restart, the taskbar may not be there yet. Tries for a while to add the icon
/// all the same. Without it there would be no way to reopen or quit the app, so `failed` is
/// called if it never works.
pub fn keep_trying(app: &AppHandle, failed: impl FnOnce(&AppHandle) + Send + 'static) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..TRIES {
            sleep(TRY_AGAIN).await;
            let (made, answer) = oneshot::channel();
            let own = app.clone();
            // Icons belong to the thread that has the windows.
            let asked = app.run_on_main_thread(move || {
                let _ = made.send(create(&own));
            });
            if asked.is_ok() && matches!(answer.await, Ok(Ok(()))) {
                tracing::info!("the tray icon is there now");
                return;
            }
        }
        failed(&app);
    });
}

/// Another way of working was chosen in the menu of the system, or the private mode.
fn switch(app: &AppHandle, id: &str) {
    CHOSEN.fetch_add(1, Ordering::Relaxed);
    let mode = MODES.iter().find(|(own, ..)| *own == id);
    let (mode, app) = (mode.map(|(.., mode)| *mode), app.clone());
    let is_private = id == PRIVATE;
    tauri::async_runtime::spawn(async move {
        let changed = match mode {
            Some(mode) => preferences::set_mode(app.clone(), mode).await,
            None if is_private => match preferences::is_private(&app).await {
                Ok(before) => menu::set_private(app.clone(), !before).await,
                Err(error) => Err(error),
            },
            None => return,
        };
        if let Err(error) = changed {
            tracing::warn!(%error, "could not switch something in the menu");
        }
        // The system has changed the tick by itself, whatever came of it.
        renew(&app);
    });
}

/// Something is there now that the menu of the system shows: another way of working, or a
/// newer version.
pub fn renew(app: &AppHandle) {
    if menu::is_our_own() {
        return;
    }
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let changed = menu(app).and_then(|menu| tray.set_menu(Some(menu)));
    if let Err(error) = changed {
        tracing::warn!(%error, "could not change the menu of the tray icon");
    }
}

/// Takes the icon away for a while, or puts it back.
pub fn set_visible(app: &AppHandle, is_visible: bool) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    if let Err(error) = tray.set_visible(is_visible) {
        tracing::warn!(%error, is_visible, "could not change the tray icon");
    }
}

fn item(app: &AppHandle, command: TrayCommand, label: &str) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, command.id(), label, true, None::<&str>)
}

/// What a right click on the agent offers. Whoever chooses something is heard by the
/// tray icon, which hears of every menu.
pub fn agent_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let own = |command: TrayCommand| item(app, command, command.label());
    let mut menu = MenuBuilder::new(app).item(&own(TrayCommand::Type)?);
    if agent::is_running(app) {
        menu = menu.item(&own(TrayCommand::StopTask)?);
    }
    if agent::marks::can_be_cleared(app) {
        menu = menu.item(&own(TrayCommand::ClearMarks)?);
    }
    let (is_awake, _) = voice::is_seen(app);
    let opens = if is_awake {
        TrayCommand::Sleep
    } else {
        TrayCommand::Wake
    };
    menu.separator()
        .item(&own(TrayCommand::OpenSettings)?)
        .item(&own(opens)?)
        .build()
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |command: TrayCommand| item(app, command, command.label());
    let preferences = app.try_state::<Models>().map(|models| {
        // Without them, nothing is ticked.
        Preferences::load(&models).unwrap_or_default()
    });
    let preferences = preferences.unwrap_or_default();
    let mut menu = MenuBuilder::new(app);
    for (id, label, mode) in MODES {
        let is_chosen = preferences.mode == mode;
        menu = menu.item(&CheckMenuItem::with_id(
            app,
            id,
            label,
            true,
            is_chosen,
            None::<&str>,
        )?);
    }
    let is_private = preferences.choices.only_app.is_some();
    let private = match &preferences.choices.last_only_app {
        Some(app) => format!("Private mode: only {}", app.name),
        None => "Private mode…".to_owned(),
    };
    menu = menu
        .separator()
        .item(&CheckMenuItem::with_id(
            app,
            PRIVATE,
            private,
            true,
            is_private,
            None::<&str>,
        )?)
        .separator();
    let mut menu = menu
        .item(&self::item(app, TrayCommand::Wake, "Open Sky-Dev")?)
        .item(&item(TrayCommand::Type)?)
        .item(&item(TrayCommand::StopTask)?)
        .item(&item(TrayCommand::ClearMarks)?)
        .separator();
    if let Some(version) = update::newer(app) {
        let label = format!("Update to {version}…");
        menu = menu.item(&self::item(app, TrayCommand::Update, &label)?);
    }
    menu.item(&item(TrayCommand::OpenSettings)?)
        .item(&item(TrayCommand::Quit)?)
        .build()
}

fn on_click(tray: &TrayIcon, event: TrayIconEvent) {
    let TrayIconEvent::Click {
        button,
        button_state: MouseButtonState::Up,
        position,
        ..
    } = event
    else {
        return;
    };
    let app = tray.app_handle().clone();
    if button == MouseButton::Right && menu::is_our_own() {
        menu::open(&app, position);
    } else if button == MouseButton::Left && !IS_MACOS {
        voice::wake(&app, Woken::ByHand);
        tauri::async_runtime::spawn(async move { keyboard::leaves_the_taskbar(&app).await });
    }
}

#[cfg(test)]
mod tests {
    use super::TrayCommand;

    #[test]
    fn every_command_is_found_by_its_own_id() {
        for command in TrayCommand::ALL {
            assert_eq!(TrayCommand::from_id(command.id()), Some(command));
        }
    }

    #[test]
    fn only_what_is_for_typing_keeps_the_keyboard() {
        let mut all = TrayCommand::ALL.to_vec();
        all.retain(|command| command.takes_the_keyboard());
        assert_eq!(
            all,
            [
                TrayCommand::Type,
                TrayCommand::OpenSettings,
                TrayCommand::Quit
            ]
        );
    }

    #[test]
    fn unknown_ids_do_nothing() {
        assert_eq!(TrayCommand::from_id(""), None);
        assert_eq!(TrayCommand::from_id("Quit"), None);
    }
}
