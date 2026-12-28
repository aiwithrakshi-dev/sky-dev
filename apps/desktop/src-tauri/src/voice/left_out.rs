//! How many sentences were not acted on today, and why. For the settings, so that the user
//! sees that it works. What was said is not kept, and neither is when.

use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::models::{Models, Result, blocking};

const SETTING: &str = "left-out";

/// Why something was left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// It was not the voice of the user, or came from the rest of the room.
    SomebodyElse,
    /// It was Sky-Dev itself.
    ItsOwnVoice,
    /// There was sound, and hardly any speech in it, or no words.
    NoSpeech,
    /// Only thanks, or what speech models write when there is nothing to hear.
    OnlyThanks,
    /// Something newer was waiting already.
    TooLate,
}

/// The counts of one day.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Counts {
    /// When it began, in seconds since 1970.
    day: i64,
    somebody_else: u32,
    its_own_voice: u32,
    no_speech: u32,
    only_thanks: u32,
    too_late: u32,
}

impl Counts {
    /// What still counts today.
    fn of_today(self, today: i64) -> Self {
        if self.day == today {
            self
        } else {
            Self {
                day: today,
                ..Self::default()
            }
        }
    }

    fn add(&mut self, why: LeftOut) {
        let count = match why {
            LeftOut::SomebodyElse => &mut self.somebody_else,
            LeftOut::ItsOwnVoice => &mut self.its_own_voice,
            LeftOut::NoSpeech => &mut self.no_speech,
            LeftOut::OnlyThanks => &mut self.only_thanks,
            LeftOut::TooLate => &mut self.too_late,
        };
        *count = count.saturating_add(1);
    }
}

fn load(models: &Models) -> Result<Counts> {
    let database = &models.database;
    let counts: Option<Counts> = database.setting(SETTING)?;
    Ok(counts.unwrap_or_default().of_today(database.today()?))
}

/// Counts one more. Nobody waits for it.
pub fn count(app: &AppHandle, why: LeftOut) {
    /// One after the other, or one of two would be lost.
    static ONE: Mutex<()> = Mutex::new(());
    tracing::info!(?why, "left something out");
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let models = app.state::<Models>();
        let counted = load(&models).and_then(|mut counts| {
            counts.add(why);
            Ok(models.database.save_setting(SETTING, &counts)?)
        });
        if let Err(error) = counted {
            tracing::warn!(%error, "could not count what was left out");
        }
    });
}

#[tauri::command]
pub async fn left_out_today(app: AppHandle) -> Result<Counts> {
    blocking(&app, load).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_day_begins_with_nothing() {
        let mut counts = Counts::default().of_today(100);
        for why in [
            LeftOut::SomebodyElse,
            LeftOut::SomebodyElse,
            LeftOut::OnlyThanks,
        ] {
            counts.add(why);
        }
        let same_day = counts.clone().of_today(100);
        assert_eq!((same_day.somebody_else, same_day.only_thanks), (2, 1));
        assert_eq!(
            counts.of_today(200),
            Counts {
                day: 200,
                ..Counts::default()
            }
        );
    }
}
