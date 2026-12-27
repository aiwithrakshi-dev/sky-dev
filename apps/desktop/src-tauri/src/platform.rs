//! Access to the operating system, for async code.

use std::sync::Arc;

use sky_platform::{Platform, PlatformError, Result};
use tauri::{AppHandle, Manager};

pub struct System(Arc<Platform>);

impl System {
    pub fn start() -> Self {
        #[cfg(windows)]
        let platform = sky_platform_windows::platform();
        #[cfg(target_os = "macos")]
        let platform = sky_platform_macos::platform();
        Self(Arc::new(platform))
    }

    pub fn platform(app: &AppHandle) -> Arc<Platform> {
        Arc::clone(&app.state::<Self>().0)
    }

    /// Runs blocking work on a thread where it cannot freeze the windows.
    pub async fn run<T: Send + 'static>(
        app: &AppHandle,
        work: impl FnOnce(&Platform) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let platform = Self::platform(app);
        tauri::async_runtime::spawn_blocking(move || work(&platform))
            .await
            .map_err(|error| PlatformError::system("The check", error))?
    }
}
