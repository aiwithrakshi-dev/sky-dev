//! The tray icon (menu bar on macOS) and its menu.

use tauri::{
    AppHandle,
    image::Image,
    menu::{MenuBuilder, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

use crate::{agent, panel, settings_window};

const IS_MACOS: bool = cfg!(target_os = "macos");

// macOS recolours a black template image to suit the menu bar.
#[cfg(target_os = "macos")]
const ICON: Image<'_> = tauri::include_image!("icons/tray-template.png");
#[cfg(not(target_os = "macos"))]
const ICON: Image<'_> = tauri::include_image!("icons/32x32.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayCommand {
    OpenPanel,
    StopTask,
    ClearMarks,
    OpenSettings,
    Quit,
}

impl TrayCommand {
    const ALL: [Self; 5] = [
        Self::OpenPanel,
        Self::StopTask,
        Self::ClearMarks,
        Self::OpenSettings,
        Self::Quit,
    ];

    const fn id(self) -> &'static str {
        match self {
            Self::OpenPanel => "open-panel",
            Self::StopTask => "stop-task",
            Self::ClearMarks => "clear-marks",
            Self::OpenSettings => "open-settings",
            Self::Quit => "quit",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::OpenPanel => "Ask Sky-Dev…",
            Self::StopTask => "Stop the task",
            Self::ClearMarks => "Clear marks",
            Self::OpenSettings => "Settings…",
            Self::Quit => "Quit Sky-Dev",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.id() == id)
    }

    fn run(self, app: &AppHandle) {
        match self {
            Self::OpenPanel => panel::show(app),
            Self::StopTask => agent::stop(app),
            Self::ClearMarks => agent::marks::clear(app),
            Self::OpenSettings => settings_window::show(app),
            Self::Quit => app.exit(0),
        }
    }
}

/// Adds the tray icon.
///
/// # Errors
///
/// Returns an error if the operating system refuses the icon or its menu.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let item = |command: TrayCommand| {
        MenuItem::with_id(app, command.id(), command.label(), true, None::<&str>)
    };
    let menu = MenuBuilder::new(app)
        .item(&item(TrayCommand::OpenPanel)?)
        .item(&item(TrayCommand::StopTask)?)
        .item(&item(TrayCommand::ClearMarks)?)
        .separator()
        .item(&item(TrayCommand::OpenSettings)?)
        .item(&item(TrayCommand::Quit)?)
        .build()?;

    TrayIconBuilder::with_id("main")
        .icon_templated(ICON)
        .tooltip("Sky-Dev")
        .menu(&menu)
        // A left click opens the menu on macOS and the panel on Windows,
        // which is what people expect on each.
        .show_menu_on_left_click(IS_MACOS)
        .on_menu_event(|app, event| {
            if let Some(command) = TrayCommand::from_id(event.id().as_ref()) {
                command.run(app);
            }
        })
        .on_tray_icon_event(on_click)
        .build(app)?;
    Ok(())
}

fn on_click(tray: &TrayIcon, event: TrayIconEvent) {
    let left_button_released = matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
    );
    if left_button_released && !IS_MACOS {
        panel::show(tray.app_handle());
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
    fn unknown_ids_do_nothing() {
        assert_eq!(TrayCommand::from_id(""), None);
        assert_eq!(TrayCommand::from_id("Quit"), None);
    }
}
