//! The package's closed sets, with the PHP twin's values.

use enums_for_rust_laravel::Helpers;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// A participant's role in a group thread. Direct threads have none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum ParticipantRole {
    /// Runs the thread: changes roles and hands ownership on. One per thread.
    Owner,
    /// Manages the thread: adds and removes members, renames, archives.
    Admin,
    /// Takes part.
    Member,
}

impl ParticipantRole {
    /// The stored value (`owner`, `admin`, `member`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
        }
    }

    /// Whether it may manage the thread: the owner and admins.
    #[must_use]
    pub const fn can_manage(self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }

    /// Whether it is the owner.
    #[must_use]
    pub const fn is_owner(self) -> bool {
        matches!(self, Self::Owner)
    }

    /// Whether it ranks above `other` (owner > admin > member).
    #[must_use]
    pub const fn outranks(self, other: Self) -> bool {
        self.rank() > other.rank()
    }

    const fn rank(self) -> u8 {
        match self {
            Self::Owner => 3,
            Self::Admin => 2,
            Self::Member => 1,
        }
    }
}

impl std::fmt::Display for ParticipantRole {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// What a message is: written by a participant, or a notice the package wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum MessageType {
    /// A participant's message.
    #[default]
    Text,
    /// A notice (joined, left, renamed); its body is a translation key.
    System,
}

impl MessageType {
    /// The stored value (`text`, `system`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::System => "system",
        }
    }
}

impl std::fmt::Display for MessageType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The API call a [`MessagingCall`](crate::data::MessagingCall) records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum MessagingOperation {
    /// A thread was started.
    Start,
    /// A direct thread was found or started.
    Direct,
    /// A message was sent.
    Send,
    /// A thread was marked read.
    MarkRead,
    /// A thread was renamed.
    Rename,
    /// A thread was archived.
    Archive,
    /// A participant signalled typing.
    Typing,
    /// A participant was added (or joined).
    AddParticipant,
    /// A participant was removed.
    RemoveParticipant,
    /// A participant left.
    Leave,
    /// A participant's role changed.
    SetRole,
    /// Ownership changed hands.
    TransferOwnership,
    /// A message was edited.
    Edit,
    /// A message was unsent.
    Delete,
    /// Old messages were pruned.
    Prune,
}
