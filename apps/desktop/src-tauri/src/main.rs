// Stops a console window from opening next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{error::Error, process::ExitCode};

fn main() -> ExitCode {
    let forgets = std::env::args().any(|argument| argument == sky_dev_lib::FORGET_KEYS);
    let done: Result<(), Box<dyn Error>> = if forgets {
        sky_dev_lib::forget_keys().map_err(Into::into)
    } else {
        sky_dev_lib::run().map_err(Into::into)
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "Sky-Dev could not start");
            eprintln!("Sky-Dev could not start: {error}");
            ExitCode::FAILURE
        }
    }
}
