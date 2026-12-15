use laravel::db::{self, col};
use laravel::model::create;
use media_library_for_rust_laravel::media_library;
use serde_json::{Map, Value, json};

use crate::data::NewMessage;
use crate::error::{Action, MessagesError};
use crate::events::MessageSent;
use crate::models::{Message, Thread};
use crate::support::{committed, keys, reads, time};

/// Sends a message into a thread: checks the sender takes part, snapshots the quoted parent,
/// stores the message and its attachments, and stamps the thread's activity (the PHP
/// `SendMessage`).
#[derive(Debug, Clone, Copy, Default)]
pub struct SendMessage;

impl SendMessage {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Sends `input`.
    ///
    /// # Errors
    ///
    /// [`MessagesError::Unauthorized`] for a sender who doesn't take part,
    /// [`MessagesError::ReplyAcrossThreads`] / [`MessagesError::AlreadyDeleted`] for a bad
    /// parent, a media error for a refused attachment, or a database error.
    pub async fn execute(&self, input: NewMessage) -> Result<Message, MessagesError> {
        let sender = input.sender.as_ref().map(keys::normalise).transpose()?;
        if let Some(sender) = &sender
            && input.require_participation
            && !reads::participates(input.thread.id, sender).await?
        {
            return Err(MessagesError::Unauthorized {
                actor: sender.clone(),
                action: Action::SendMessages,
            });
        }
        let mut meta = input.meta.clone();
        if let Some(parent) = input.parent_message_id {
            meta.insert("quote".to_owned(), quote(&input.thread, parent).await?);
        }
        let message = committed::transaction(async move || store(input, sender, meta).await).await?;
        // After the write: a failing host listener is reported, never returned (no retry
        // may store the write twice).
        committed::reported(
            MessageSent {
                message: message.clone(),
            }
            .dispatch()
            .await
            .map_err(MessagesError::lift),
        );
        Ok(message)
    }
}

async fn store(
    input: NewMessage,
    sender: Option<package_toolkit_for_rust_laravel::reference::ModelRef>,
    meta: Map<String, Value>,
) -> Result<Message, MessagesError> {
    let thread_id = input.thread.id;
    lock(thread_id).await?;
    let (sender_type, sender_id) = match &sender {
        Some(sender) => (Some(sender.kind.clone()), Some(keys::key(sender)?)),
        None => (None, None),
    };
    let message = create!(Message {
        thread_id,
        parent_message_id: input.parent_message_id,
        sender_type,
        sender_id,
        message: input.body,
        kind: input.kind,
        meta: (!meta.is_empty()).then(|| laravel::db::Json(meta)),
    })
    .await?;
    if !input.attachments.is_empty() || !input.uploads.is_empty() {
        let bucket = message.attachments_bucket();
        let media = media_library().await?;
        for token in &input.attachments {
            media.bind_draft(token, message.model_ref(), &bucket).await?;
        }
        for upload in input.uploads {
            media
                .add(upload.to(message.model_ref()).to_bucket(bucket.clone()))
                .await?;
        }
    }
    touch(thread_id).await?;
    Ok(message)
}

/// Locks the thread's row until the transaction ends.
pub(crate) async fn lock(thread_id: crate::MessagingId) -> Result<(), MessagesError> {
    db::table("messaging_threads")
        .filter(col("id").eq(thread_id))
        .lock_for_update()
        .value::<crate::MessagingId>("id")
        .await?;
    Ok(())
}

/// Stamps the thread's `last_activity_at` (and `updated_at`), without model events.
pub(crate) async fn touch(thread_id: crate::MessagingId) -> Result<(), MessagesError> {
    let now = time::now();
    db::table("messaging_threads")
        .filter(col("id").eq(thread_id))
        .update(laravel::db::values! { last_activity_at: now, updated_at: now })
        .await?;
    Ok(())
}

/// The quote snapshot of the parent `parent` in `thread`.
async fn quote(thread: &Thread, parent: crate::MessagingId) -> Result<Value, MessagesError> {
    let Some(parent) = Message::query().find(parent).await? else {
        return Err(MessagesError::ReplyAcrossThreads);
    };
    if parent.thread_id != thread.id {
        return Err(MessagesError::ReplyAcrossThreads);
    }
    if parent.trashed() {
        return Err(MessagesError::AlreadyDeleted(parent.id));
    }
    Ok(json!({
        "id": parent.id,
        "sender_id": parent.sender_id,
        "sender_type": parent.sender_type,
        "excerpt": parent.preview(),
    }))
}
