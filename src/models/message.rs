use laravel::db::{self, Condition, Json, col};
use laravel::model::{BelongsTo, Changes, Faker, Hooks, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Map, Value};

use crate::enums::MessageType;
use crate::error::MessagesError;
use crate::models::{Participant, Thread};
use crate::support::{keys, preview, time};

/// A message (`messaging_messages`): a participant's text, or a system notice whose body is a
/// translation key. Soft-deleted when unsent: `Message::query()` sees every row, [`Message::kept`]
/// is the live-rows filter.
#[model(table = "messaging_messages", morph = "messaging_message", hooks)]
pub struct Message {
    /// The key.
    pub id: crate::MessagingId,
    /// The thread.
    pub thread_id: crate::MessagingId,
    /// The sender's morph name; `None` for a system notice.
    pub sender_type: Option<String>,
    /// The sender's key.
    pub sender_id: Option<crate::HostKey>,
    /// The body (a translation key for a system notice).
    pub message: String,
    /// When it was sent.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was unsent.
    pub deleted_at: Option<Timestamp>,
    /// The message it replies to.
    pub parent_message_id: Option<crate::MessagingId>,
    /// Text or system.
    #[default]
    #[column("type")]
    pub kind: MessageType,
    /// The quote snapshot (`quote`), the edit stamp (`edited_at`), a notice's replacements.
    pub meta: Option<Json<Map<String, Value>>>,

    /// The thread.
    #[belongs_to]
    pub thread: BelongsTo<Thread>,
}

impl Message {
    /// Rows not unsent (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("messaging_messages.deleted_at").is_null()
    }

    /// The unsent rows only.
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("messaging_messages.deleted_at").is_not_null()
    }

    /// The messages of `thread`.
    #[must_use]
    pub fn in_thread(thread: crate::MessagingId) -> Condition {
        col("messaging_messages.thread_id").eq(thread)
    }

    /// The messages `participant` hasn't read: not unsent, in a thread that isn't trashed, not their own,
    /// and past their read pointer (or, once the pointer message is pruned, newer than their
    /// `read_at`). The PHP `unreadFor` scope, without the thread context limit the API adds.
    ///
    /// # Errors
    ///
    /// A key that is not an integer.
    pub fn unread_for(participant: &ModelRef) -> Result<Condition, MessagesError> {
        let id = keys::key(participant)?;
        let kind = participant.kind.clone();
        let thread_kept = db::exists(
            db::table("messaging_threads")
                .filter(col("messaging_threads.id").eq(col("messaging_messages.thread_id")))
                .filter(col("messaging_threads.deleted_at").is_null()),
        );
        let not_own = col("messaging_messages.sender_id").is_null()
            | col("messaging_messages.sender_id").ne(id)
            | col("messaging_messages.sender_type").ne(kind.clone());
        let pointer = col("messaging_participants.last_read_message_id").is_null()
            | (col("last_read.id").is_null()
                & (col("messaging_participants.read_at").is_null()
                    | col("messaging_participants.read_at").lt(col("messaging_messages.created_at"))))
            | col("last_read.created_at").lt(col("messaging_messages.created_at"))
            | (col("last_read.created_at").eq(col("messaging_messages.created_at"))
                & col("last_read.id").lt(col("messaging_messages.id")));
        let past_pointer = db::exists(
            db::table("messaging_participants")
                .left_join(
                    "messaging_messages as last_read",
                    col("last_read.id").eq(col("messaging_participants.last_read_message_id")),
                )
                .filter(col("messaging_participants.thread_id").eq(col("messaging_messages.thread_id")))
                .filter(col("messaging_participants.participant_id").eq(id))
                .filter(col("messaging_participants.participant_type").eq(kind))
                .filter(col("messaging_participants.deleted_at").is_null())
                .filter(pointer),
        );
        Ok(Self::kept() & thread_kept & not_own & past_pointer)
    }

    /// This message as a host-model reference (`messaging_message`, its key): what its
    /// attachments' media rows point at.
    #[must_use]
    pub fn model_ref(&self) -> ModelRef {
        Self::model_ref_of(self.id)
    }

    /// The reference of the message keyed `id`.
    pub(crate) fn model_ref_of(id: crate::MessagingId) -> ModelRef {
        ModelRef::new(<Self as laravel::model::Model>::META.morph, id)
    }

    /// Who sent it; `None` for a system notice.
    #[must_use]
    pub fn sender(&self) -> Option<ModelRef> {
        keys::stored(self.sender_type.as_ref(), self.sender_id)
    }

    /// Whether it was unsent.
    #[must_use]
    pub const fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Whether `actor` wrote it.
    #[must_use]
    pub fn is_sent_by(&self, actor: &ModelRef) -> bool {
        self.sender().is_some_and(|sender| keys::same(&sender, actor))
    }

    /// A meta value.
    #[must_use]
    pub fn meta_value(&self, key: &str) -> Option<&Value> {
        self.meta.as_ref().and_then(|meta| meta.0.get(key))
    }

    /// The preview: a notice rendered, an unsent message's placeholder, or the body cut to
    /// `MESSAGES_PREVIEW_LENGTH`.
    #[must_use]
    pub fn preview(&self) -> String {
        preview::of(self)
    }

    /// Whether `participant` has read up to it.
    ///
    /// # Errors
    ///
    /// A key that is not an integer, or a database error.
    pub async fn is_read_by(&self, participant: &ModelRef) -> Result<bool, MessagesError> {
        let id = keys::key(participant)?;
        Ok(Participant::query()
            .filter(Participant::in_thread(self.thread_id))
            .filter(col("messaging_participants.participant_type").eq(participant.kind.clone()))
            .filter(col("messaging_participants.participant_id").eq(id))
            .filter(Participant::kept())
            .filter(Participant::read_up_to(self))
            .exists()
            .await?)
    }

    /// Its thread (trashed or not, whatever the context).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn find_thread(&self) -> Result<Option<Thread>, MessagesError> {
        Ok(Thread::query().find(self.thread_id).await?)
    }

    /// Restores an unsent message (no permission check: the PHP `$message->restore()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn restore(&mut self) -> Result<(), MessagesError> {
        laravel::model::update!(self { deleted_at: None }).await?;
        Ok(())
    }

    /// Deletes it for good (the PHP `forceDelete()`); its attachments go too when
    /// `MESSAGES_MEDIA_CLEANUP_ON_FORCE_DELETE` is on.
    ///
    /// # Errors
    ///
    /// A media or database error.
    pub async fn force_delete(self) -> Result<(), MessagesError> {
        self.delete().await?;
        Ok(())
    }
}

impl Hooks for Message {
    // An edit is recorded where it happens, in `meta.edited_at`: `updated_at` can't tell one
    // apart, because an unsend and a restore stamp it too.
    fn updating(&mut self, changes: &Changes<Self>) -> impl Future<Output = laravel::Result<()>> + Send {
        if changes.has(Self::message) {
            let mut meta = self.meta.take().map_or_default(|meta| meta.0);
            meta.insert("edited_at".to_owned(), Value::String(time::iso(time::now())));
            self.meta = Some(Json(meta));
        }
        std::future::ready(Ok(()))
    }
}

/// Builds text messages in a new thread, without a sender (the PHP `MessageFactory`).
#[factory(Message)]
pub struct MessageFactory;

impl MessageFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Message> {
        create!(Message {
            thread: Thread::factory(),
            message: fake.sentence(),
            kind: MessageType::Text,
        })
    }

    /// In `thread`.
    #[must_use]
    pub fn in_thread(self, thread: &Thread) -> Self {
        let id = thread.id;
        self.state(move |message, _| message.thread_id(id))
    }

    /// Sent by `sender`.
    ///
    /// # Panics
    ///
    /// When the reference has a non-integer key.
    #[must_use]
    pub fn from(self, sender: &ModelRef) -> Self {
        let (kind, id) = parts(sender);
        self.state(move |message, _| message.sender_type(Some(kind.clone())).sender_id(Some(id)))
    }

    /// A system notice (no sender).
    #[must_use]
    pub fn system(self) -> Self {
        self.state(|message, _| {
            message
                .kind(MessageType::System)
                .sender_type(None::<String>)
                .sender_id(None::<crate::HostKey>)
        })
    }
}

// A factory is test tooling: a string key here is a mistake in the test, not host input.
#[allow(clippy::panic)]
pub(crate) fn parts(reference: &ModelRef) -> (String, crate::HostKey) {
    let Ok(id) = keys::key(reference) else {
        panic!(
            "the messaging columns hold {} keys; [{}] has the key [{}]",
            keys::host_key_type(),
            reference.kind,
            reference.id
        )
    };
    (reference.kind.clone(), id)
}
