//! The agent: it looks at the screen, asks a model for the next step, checks
//! that step with the safety gate, and shows it or carries it out.
//!
//! Knows nothing about an operating system or a model vendor. It works through
//! [`Desktop`], [`Hands`] and [`Person`], and the traits in `sky-providers`.
//! [`SystemSpeaker`] is the one exception: it is the system's voice behind
//! the `Speaker` trait.

mod action;
mod agent;
mod digits;
mod follow;
mod gate;
mod hands;
mod here;
mod language;
mod look;
mod memory;
mod pace;
mod prompt;
mod screen;
mod session;
mod speaker;
mod takeover;
mod talk;

pub use action::{Action, ClickKind, Direction, Place, Shape, Step, parse, tools};
pub use agent::{
    Agent, Annotation, Confirmation, Deed, Desktop, Event, HandedBack, Hands, Mode, Move, Outcome,
    Person, Refusal, Settings, StepReport, Taken, Whereabouts,
};
pub use digits::{digit_named, digits_in};
pub use follow::Glance;
pub use gate::{Asks, Caution, Risk, Target, Verdict, is_a_bare_secret, judge};
pub use hands::{Access, BackgroundHands, ControlHands, HandedOver, leave_our_window};
pub use language::Language;
pub use look::{Secrets, look_at_focus, look_at_pointer, look_at_screen, look_at_window};
pub use memory::{Learn, Learned, Lesson, may_teach, may_teach_a_way, that_help};
pub use pace::Pace;
pub use prompt::answered;
pub use screen::{Observation, Shot};
pub use session::Session;
pub use speaker::{SystemSpeaker, aloud};
pub use takeover::{Reaction, TakeoverWatch};
pub use talk::{Exchange, Manner, Talk, Talked};
