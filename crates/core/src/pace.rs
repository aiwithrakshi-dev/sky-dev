use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How much time the user wants between the steps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pace {
    /// One step at a time, so that they can follow and stop it.
    Careful,
    #[default]
    Normal,
    /// As quick as the apps allow.
    Fast,
}

impl Pace {
    /// How many steps of one reply are carried out without another look by the
    /// model. More would be a model that does not look where it is going.
    #[must_use]
    pub const fn most_at_once(self) -> usize {
        match self {
            Self::Careful => 1,
            Self::Normal | Self::Fast => 5,
        }
    }

    /// How long a step is pointed out before it really happens.
    #[must_use]
    pub const fn notice(self) -> Duration {
        Duration::from_millis(match self {
            Self::Careful => 1000,
            Self::Normal => 150,
            Self::Fast => 40,
        })
    }

    /// For the app to show what a step did, before the next look at the screen.
    #[must_use]
    pub const fn settle(self) -> Duration {
        Duration::from_millis(match self {
            Self::Careful => 600,
            Self::Normal => 250,
            Self::Fast => 100,
        })
    }
}
