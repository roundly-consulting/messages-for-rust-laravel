//! The package's models, each with its factory.

mod message;
mod participant;
mod thread;

pub(crate) use message::parts;
pub use message::{Message, MessageFactory};
pub use participant::{Participant, ParticipantFactory};
pub use thread::{Thread, ThreadFactory};
