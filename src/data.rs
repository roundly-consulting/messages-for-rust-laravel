//! The inputs of the actions and the API (the PHP DTOs).

use media_library_for_rust_laravel::data::AddMedia;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Map, Value};

use crate::enums::{MessageType, MessagingOperation, ParticipantRole};
use crate::models::{Message, Participant, Thread};

/// A thread to start (the PHP `CreateThreadData`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[must_use]
pub struct NewThread {
    /// The name.
    pub name: Option<String>,
    /// Public; `None` follows `THREADS_PUBLIC` (direct threads are never public).
    pub is_public: Option<bool>,
    /// Open to join; `None` follows `THREADS_EVERYONE_CAN_JOIN` (never for a direct thread).
    pub everyone_can_join: Option<bool>,
    /// A direct thread.
    pub is_direct: bool,
    /// The participants: the first owns a group thread, the rest are members.
    pub participants: Vec<ModelRef>,
    /// A direct thread's pair key; `None` derives it from the participants.
    pub direct_key: Option<String>,
    /// The context; `None` takes the current one.
    pub context: Option<ModelRef>,
}

impl NewThread {
    /// A group thread named `name`.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::default()
        }
    }

    /// A direct thread between `first` and `second`.
    pub fn direct(first: ModelRef, second: ModelRef) -> Self {
        Self {
            is_direct: true,
            participants: vec![first, second],
            ..Self::default()
        }
    }

    /// With `participants`.
    pub fn with_participants(mut self, participants: impl IntoIterator<Item = ModelRef>) -> Self {
        self.participants.extend(participants);
        self
    }

    /// In `context`.
    pub fn in_context(mut self, context: ModelRef) -> Self {
        self.context = Some(context);
        self
    }
}

/// A message to send (the PHP `SendMessageData`).
#[derive(Debug, Clone)]
#[must_use]
pub struct NewMessage {
    /// The thread.
    pub thread: Thread,
    /// The sender; `None` for a system notice.
    pub sender: Option<ModelRef>,
    /// The body (a translation key for a system notice).
    pub body: String,
    /// Text or system.
    pub kind: MessageType,
    /// Extra meta (a notice's replacements).
    pub meta: Map<String, Value>,
    /// The message it replies to.
    pub parent_message_id: Option<crate::MessagingId>,
    /// Draft upload tokens to bind as attachments.
    pub attachments: Vec<String>,
    /// Files to store as attachments (owner and bucket are set by the package).
    pub uploads: Vec<AddMedia>,
    /// Refuse a sender who doesn't take part (the default).
    pub require_participation: bool,
}

impl NewMessage {
    /// `body` into `thread`, from no one yet.
    pub fn new(thread: &Thread, body: impl Into<String>) -> Self {
        Self {
            thread: thread.clone(),
            sender: None,
            body: body.into(),
            kind: MessageType::Text,
            meta: Map::new(),
            parent_message_id: None,
            attachments: Vec::new(),
            uploads: Vec::new(),
            require_participation: true,
        }
    }

    /// From `sender`.
    pub fn from(mut self, sender: ModelRef) -> Self {
        self.sender = Some(sender);
        self
    }
}

/// A participant to add (the PHP `AddParticipantData`).
#[derive(Debug, Clone)]
#[must_use]
pub struct NewParticipant {
    /// The thread.
    pub thread: Thread,
    /// Who joins.
    pub participant: ModelRef,
    /// Their role; `None` is a member (the first participant owns the thread).
    pub role: Option<ParticipantRole>,
    /// Who adds them; `None` skips the permission checks. Themselves = joining.
    pub actor: Option<ModelRef>,
    /// Set while the thread is being started: a direct thread still takes its two.
    pub creating_thread: bool,
}

impl NewParticipant {
    /// `participant` into `thread`.
    pub fn new(thread: &Thread, participant: ModelRef) -> Self {
        Self {
            thread: thread.clone(),
            participant,
            role: None,
            actor: None,
            creating_thread: false,
        }
    }
}

/// A participant to remove (the PHP `RemoveParticipantData`).
#[derive(Debug, Clone)]
pub struct ParticipantRemoval {
    /// The thread.
    pub thread: Thread,
    /// Who leaves.
    pub participant: ModelRef,
    /// Who removes them; `None` skips the permission checks. Themselves = leaving.
    pub actor: Option<ModelRef>,
}

/// A role change (the PHP `SetParticipantRoleData`).
#[derive(Debug, Clone)]
pub struct RoleChange {
    /// The thread.
    pub thread: Thread,
    /// Whose role changes.
    pub participant: ModelRef,
    /// The new role (never the owner: ownership changes hands by transfer).
    pub role: ParticipantRole,
    /// Who changes it; `None` skips the permission checks.
    pub actor: Option<ModelRef>,
}

/// An edit (the PHP `EditMessageData`).
#[derive(Debug, Clone)]
pub struct MessageEdit {
    /// The message.
    pub message: Message,
    /// The new body.
    pub body: String,
    /// Who edits it; `None` skips the permission checks.
    pub actor: Option<ModelRef>,
}

/// A prune (the PHP `PruneMessagesData`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prune {
    /// Delete messages older than this many days (at least 1).
    pub days: i64,
    /// Only in this thread.
    pub thread_id: Option<crate::MessagingId>,
}

/// One page of a thread list or of a thread's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct Listing {
    /// Rows per page (15 by default).
    pub per_page: u64,
    /// The page; `None` reads the request's `page_name` query value.
    pub page: Option<u64>,
    /// The query parameter of the page.
    pub page_name: String,
    /// Only threads in this context.
    pub context: Option<ModelRef>,
}

impl Default for Listing {
    fn default() -> Self {
        Self {
            per_page: 15,
            page: None,
            page_name: "page".to_owned(),
            context: None,
        }
    }
}

impl Listing {
    /// Page `page`.
    pub fn page(page: u64) -> Self {
        Self {
            page: Some(page),
            ..Self::default()
        }
    }

    /// With `per_page` rows.
    pub fn per_page(mut self, per_page: u64) -> Self {
        self.per_page = per_page;
        self
    }

    /// Reading the page from `page_name`.
    pub fn page_name(mut self, page_name: impl Into<String>) -> Self {
        self.page_name = page_name.into();
        self
    }

    /// Only threads in `context`.
    pub fn in_context(mut self, context: ModelRef) -> Self {
        self.context = Some(context);
        self
    }
}

/// What a recorded API call returned.
#[derive(Debug, Clone)]
pub enum CallResult {
    /// Nothing.
    None,
    /// A thread.
    Thread(Thread),
    /// A message.
    Message(Message),
    /// A participant.
    Participant(Participant),
    /// A count (prune).
    Count(u64),
}

/// One API call, as [`MessagesFake`](crate::MessagesFake) records it (the PHP `MessagingCall`).
#[derive(Debug, Clone)]
pub struct MessagingCall {
    /// What was called.
    pub operation: MessagingOperation,
    /// The thread it ran on.
    pub thread: Option<Thread>,
    /// The message it ran on.
    pub message: Option<Message>,
    /// The participant it was about (the sender of a sent message).
    pub participant: Option<ModelRef>,
    /// Who acted.
    pub actor: Option<ModelRef>,
    /// The body or name.
    pub text: Option<String>,
    /// The role.
    pub role: Option<ParticipantRole>,
    /// The prune window.
    pub days: Option<i64>,
    /// The requested context.
    pub context: Option<ModelRef>,
    /// What it returned.
    pub result: CallResult,
    /// Whether it created the thread or the participant it returned (a found direct thread or
    /// an existing participant was not).
    pub created: bool,
}

impl MessagingCall {
    pub(crate) fn new(operation: MessagingOperation) -> Self {
        Self {
            operation,
            thread: None,
            message: None,
            participant: None,
            actor: None,
            text: None,
            role: None,
            days: None,
            context: None,
            result: CallResult::None,
            created: false,
        }
    }
}
