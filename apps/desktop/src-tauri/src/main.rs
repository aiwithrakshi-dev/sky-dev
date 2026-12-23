// Stops a console window from opening next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    match sky_dev_lib::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "Sky-Dev could not start");
            eprintln!("Sky-Dev could not start: {error}");
            ExitCode::FAILURE
        }
    }
}
