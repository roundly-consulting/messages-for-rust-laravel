//! The package's events, with the PHP twin's names and fields. Each is dispatched once its
//! action's work is stored, so its listeners run after the commit.

use laravel::broadcast::{Broadcast, Channel};
use laravel::event::Event;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::Value;

use crate::models::{Message, Participant, Thread};

/// A thread was started.
#[derive(Debug, Clone, Event)]
pub struct ThreadCreated {
    /// The thread.
    pub thread: Thread,
}

/// A participant marked a thread read.
#[derive(Debug, Clone, Event)]
pub struct ThreadRead {
    /// The participant, with its new read pointer.
    pub participant: Participant,
}

/// A thread was renamed.
#[derive(Debug, Clone, Event)]
pub struct ThreadRenamed {
    /// The thread, with its new name.
    pub thread: Thread,
    /// The name it had.
    pub previous: Option<String>,
}

/// A thread was archived.
#[derive(Debug, Clone, Event)]
pub struct ThreadArchived {
    /// The thread.
    pub thread: Thread,
}

/// A message was sent (system notices included).
#[derive(Debug, Clone, Event)]
pub struct MessageSent {
    /// The message.
    pub message: Message,
}

/// A message was edited.
#[derive(Debug, Clone, Event)]
pub struct MessageEdited {
    /// The message, with its new body.
    pub message: Message,
}

/// A message was unsent.
#[derive(Debug, Clone, Event)]
pub struct MessageDeleted {
    /// The message, unsent.
    pub message: Message,
}

/// A participant joined a thread.
#[derive(Debug, Clone, Event)]
pub struct ParticipantJoined {
    /// The new participation.
    pub participant: Participant,
}

/// A participant left a thread (or was removed).
#[derive(Debug, Clone, Event)]
pub struct ParticipantLeft {
    /// The thread.
    pub thread: Thread,
    /// Who left.
    pub participant: ModelRef,
}

/// A participant is typing: broadcast only, on the thread's messages channel, as
/// `{thread_id, participant}` (the participant as the host renders the `messages.participant`
/// reference).
#[derive(Debug, Clone, Event)]
#[event(broadcast)]
pub struct ParticipantTyping {
    /// The thread.
    pub thread: Thread,
    /// Who is typing.
    pub participant: ModelRef,
    pub(crate) channel: String,
    pub(crate) name: String,
    pub(crate) payload: Value,
}

impl Broadcast for ParticipantTyping {
    fn broadcast_on(&self) -> laravel::Result<Vec<Channel>> {
        Ok(vec![Channel::private(self.channel.clone())?])
    }

    fn broadcast_as(&self) -> &str {
        &self.name
    }

    fn broadcast_with(&self) -> laravel::Result<Value> {
        Ok(self.payload.clone())
    }
}

/// A model change of a thread, message or participant, broadcast as the PHP twin's models
/// broadcast theirs (`messaging.message.sent`, `messaging.participant.joined`,
/// `messaging.thread.created`, …). Only sent while `REALTIME_MESSAGES` is on.
#[derive(Debug, Clone, Event)]
#[event(broadcast)]
pub struct MessagingBroadcast {
    /// The broadcast name.
    pub name: String,
    /// The channels, without their `private-` prefix.
    pub channels: Vec<String>,
    /// Whether the channels are public (a public thread's announcement).
    pub public: bool,
    /// The payload.
    pub payload: Value,
}

impl Broadcast for MessagingBroadcast {
    fn broadcast_on(&self) -> laravel::Result<Vec<Channel>> {
        self.channels
            .iter()
            .map(|name| {
                if self.public {
                    Channel::public(name.clone())
                } else {
                    Channel::private(name.clone())
                }
            })
            .collect()
    }

    fn broadcast_as(&self) -> &str {
        &self.name
    }

    fn broadcast_with(&self) -> laravel::Result<Value> {
        Ok(self.payload.clone())
    }

    fn broadcast_when(&self) -> bool {
        !self.channels.is_empty()
    }
}
