//! The JSON shapes the PHP twin's API resources send (`ThreadResource`, `MessageResource`,
//! `ParticipantResource`). Host models render through the reference renderer under the
//! `messages.participant` and `messages.context` roles, so no class name reaches the wire; the
//! default renderer sends `{id, type}` with the morph name's class basename.

use package_toolkit_for_rust_laravel::reference::{self, ModelRef};
use serde_json::{Map, Value, json};

use crate::enums::MessageType;
use crate::error::MessagesError;
use crate::models::{Message, Participant, Thread};
use crate::support::broadcasts::PARTICIPANT_ROLE;
use crate::support::{keys, reads, time};

/// The reference role thread contexts render under.
pub const CONTEXT_ROLE: &str = "messages.context";

/// A thread, as `ThreadResource` sends it: `{id, name, is_direct, is_public, is_archived,
/// last_activity_at}`, plus the parts asked for.
#[derive(Debug, Clone)]
#[must_use]
pub struct ThreadResource {
    thread: Thread,
    unread_for: Option<ModelRef>,
    latest_message: bool,
    participants: bool,
    context: bool,
}

impl ThreadResource {
    /// The bare thread.
    pub fn new(thread: &Thread) -> Self {
        Self {
            thread: thread.clone(),
            unread_for: None,
            latest_message: false,
            participants: false,
            context: false,
        }
    }

    /// An inbox row of `participant`: with their `unread_count`, the `latest_message` (with its
    /// sender) and the current `participants`.
    pub fn inbox(thread: &Thread, participant: &ModelRef) -> Self {
        Self::new(thread)
            .with_unread_count_for(participant)
            .with_latest_message()
            .with_participants()
    }

    /// With `unread_count` for `participant`.
    pub fn with_unread_count_for(mut self, participant: &ModelRef) -> Self {
        self.unread_for = Some(participant.clone());
        self
    }

    /// With `latest_message` (and its sender).
    pub fn with_latest_message(mut self) -> Self {
        self.latest_message = true;
        self
    }

    /// With the current `participants` (and who they are).
    pub fn with_participants(mut self) -> Self {
        self.participants = true;
        self
    }

    /// With `context` (when the thread has one).
    pub fn with_context(mut self) -> Self {
        self.context = true;
        self
    }

    /// The JSON.
    ///
    /// # Errors
    ///
    /// A database or rendering error.
    pub async fn to_json(&self) -> Result<Value, MessagesError> {
        let thread = &self.thread;
        let mut json = Map::new();
        json.insert("id".to_owned(), json!(thread.id));
        json.insert("name".to_owned(), json!(thread.name));
        json.insert("is_direct".to_owned(), json!(thread.is_direct));
        json.insert("is_public".to_owned(), json!(thread.is_public));
        json.insert("is_archived".to_owned(), json!(thread.is_archived()));
        json.insert("last_activity_at".to_owned(), json!(time::iso(thread.last_activity_at)));
        if let Some(participant) = &self.unread_for {
            let participant = keys::normalise(participant)?;
            let count = reads::unread_count(&participant, Some(thread.id), None).await?;
            json.insert("unread_count".to_owned(), json!(count));
        }
        if self.latest_message {
            let latest = match thread.latest_message().await? {
                Some(message) => MessageResource::new(&message).with_sender().to_json().await?,
                None => Value::Null,
            };
            json.insert("latest_message".to_owned(), latest);
        }
        if self.participants {
            let mut rows = Vec::new();
            for participant in thread.participants().await? {
                rows.push(
                    ParticipantResource::new(&participant)
                        .with_participant()
                        .to_json()
                        .await?,
                );
            }
            json.insert("participants".to_owned(), Value::Array(rows));
        }
        if self.context
            && let Some(context) = thread.context()
        {
            json.insert(
                "context".to_owned(),
                reference::render_one(CONTEXT_ROLE, &context).await?,
            );
        }
        Ok(Value::Object(json))
    }
}

/// A message, as `MessageResource` sends it: `{id, thread_id, type, body, preview, is_deleted,
/// reply_to, sent_at, edited_at}`, plus `sender` when asked for.
#[derive(Debug, Clone)]
#[must_use]
pub struct MessageResource {
    message: Message,
    sender: bool,
}

impl MessageResource {
    /// The message.
    pub fn new(message: &Message) -> Self {
        Self {
            message: message.clone(),
            sender: false,
        }
    }

    /// With `sender` (`null` for a system notice).
    pub fn with_sender(mut self) -> Self {
        self.sender = true;
        self
    }

    /// The JSON.
    ///
    /// # Errors
    ///
    /// A rendering error.
    pub async fn to_json(&self) -> Result<Value, MessagesError> {
        let message = &self.message;
        let mut json = Map::new();
        json.insert("id".to_owned(), json!(message.id));
        json.insert("thread_id".to_owned(), json!(message.thread_id));
        json.insert("type".to_owned(), json!(message.kind.as_str()));
        json.insert(
            "body".to_owned(),
            if message.trashed() {
                Value::Null
            } else {
                json!(message.message)
            },
        );
        json.insert("preview".to_owned(), json!(message.preview()));
        json.insert("is_deleted".to_owned(), json!(message.trashed()));
        if self.sender {
            let sender = match message.sender() {
                Some(sender) => reference::render_one(PARTICIPANT_ROLE, &sender).await?,
                None => Value::Null,
            };
            json.insert("sender".to_owned(), sender);
        }
        json.insert("reply_to".to_owned(), reply_to(message));
        json.insert("sent_at".to_owned(), json!(message.created_at.map(time::iso)));
        json.insert("edited_at".to_owned(), edited_at(message));
        Ok(Value::Object(json))
    }
}

fn edited_at(message: &Message) -> Value {
    match message.meta_value("edited_at") {
        Some(Value::String(stamp)) if message.kind == MessageType::Text && !stamp.is_empty() => json!(stamp),
        _ => Value::Null,
    }
}

fn reply_to(message: &Message) -> Value {
    let Some(parent) = message.parent_message_id else {
        return Value::Null;
    };
    let quote = match message.meta_value("quote") {
        Some(Value::Object(quote)) => quote.clone(),
        _ => Map::new(),
    };
    let sender_type = match quote.get("sender_type") {
        Some(Value::String(kind)) if !kind.is_empty() => json!(keys::basename(kind)),
        _ => Value::Null,
    };
    json!({
        "id": parent,
        "excerpt": quote.get("excerpt").cloned().unwrap_or(Value::Null),
        "sender_id": quote.get("sender_id").cloned().unwrap_or(Value::Null),
        "sender_type": sender_type,
    })
}

/// A participation, as `ParticipantResource` sends it: `{id, role, read_at, joined_at}`, plus
/// `participant` when asked for.
#[derive(Debug, Clone)]
#[must_use]
pub struct ParticipantResource {
    participant: Participant,
    with_participant: bool,
}

impl ParticipantResource {
    /// The participation.
    pub fn new(participant: &Participant) -> Self {
        Self {
            participant: participant.clone(),
            with_participant: false,
        }
    }

    /// With `participant` (who it is).
    pub fn with_participant(mut self) -> Self {
        self.with_participant = true;
        self
    }

    /// The JSON.
    ///
    /// # Errors
    ///
    /// A rendering error.
    pub async fn to_json(&self) -> Result<Value, MessagesError> {
        let participant = &self.participant;
        let mut json = Map::new();
        json.insert("id".to_owned(), json!(participant.id));
        json.insert(
            "role".to_owned(),
            json!(participant.role.map(crate::enums::ParticipantRole::as_str)),
        );
        json.insert("read_at".to_owned(), json!(participant.read_at.map(time::iso)));
        json.insert("joined_at".to_owned(), json!(participant.created_at.map(time::iso)));
        if self.with_participant {
            json.insert(
                "participant".to_owned(),
                reference::render_one(PARTICIPANT_ROLE, &participant.participant()).await?,
            );
        }
        Ok(Value::Object(json))
    }
}
