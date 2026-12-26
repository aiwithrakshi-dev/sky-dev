//! The agent: it looks at the screen, asks a model for the next step, checks
//! that step with the safety gate, and shows it or carries it out.
//!
//! Knows nothing about an operating system or a model vendor. It works through
//! [`Desktop`], [`Hands`] and [`Person`], and the traits in `sky-providers`.
//! [`SystemSpeaker`] is the one exception: it is the system's voice behind
//! the `Speaker` trait.

mod action;
mod agent;
mod follow;
mod gate;
mod hands;
mod here;
mod look;
mod names;
mod pace;
mod prompt;
mod screen;
mod session;
mod speaker;
mod takeover;

pub use action::{Action, ClickKind, Direction, Place, Shape, Step, parse, tools};
pub use agent::{
    Agent, Annotation, Confirmation, Deed, Desktop, Event, HandedBack, Hands, Mode, Move, Outcome,
    Person, Refusal, Settings, StepReport, Taken,
};
pub use follow::Glance;
pub use gate::{Caution, Risk, Target, Verdict, is_a_bare_secret, judge};
pub use hands::{Access, BackgroundHands, ControlHands, HandedOver, leave_our_window};
pub use look::{Secrets, look_at_focus, look_at_pointer, look_at_screen, look_at_window};
pub use names::{app_known_as, app_name};
pub use pace::Pace;
pub use screen::{Observation, Shot};
pub use session::Session;
pub use speaker::{SystemSpeaker, aloud};
pub use takeover::{Reaction, TakeoverWatch};
