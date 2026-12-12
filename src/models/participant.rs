use laravel::db::{self, Condition, col};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::enums::ParticipantRole;
use crate::error::MessagesError;
use crate::models::parts;
use crate::models::{Message, Thread};
use crate::support::keys;

/// A model taking part in a thread (`messaging_participants`): its role and its read pointer.
/// Soft-deleted when it leaves: `Participant::query()` sees every row, [`Participant::kept`] is
/// the current participants.
#[model(table = "messaging_participants", morph = "messaging_participant")]
pub struct Participant {
    /// The key.
    pub id: crate::MessagingId,
    /// The thread.
    pub thread_id: crate::MessagingId,
    /// The participating model's morph name.
    pub participant_type: String,
    /// The participating model's key.
    pub participant_id: crate::HostKey,
    /// When it last marked the thread read.
    pub read_at: Option<Timestamp>,
    /// When it joined.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it left.
    pub deleted_at: Option<Timestamp>,
    /// The newest message when it last marked the thread read.
    pub last_read_message_id: Option<crate::MessagingId>,
    /// Its role; `None` in a direct thread.
    pub role: Option<ParticipantRole>,

    /// The thread.
    #[belongs_to]
    pub thread: BelongsTo<Thread>,
}

impl Participant {
    /// Current participants: those who haven't left (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("messaging_participants.deleted_at").is_null()
    }

    /// Those who left.
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("messaging_participants.deleted_at").is_not_null()
    }

    /// The participants of `thread`.
    #[must_use]
    pub fn in_thread(thread: crate::MessagingId) -> Condition {
        col("messaging_participants.thread_id").eq(thread)
    }

    /// The participations of `participant`.
    ///
    /// # Errors
    ///
    /// A key that is not an integer.
    pub fn of(participant: &ModelRef) -> Result<Condition, MessagesError> {
        let id = keys::key(participant)?;
        Ok(
            col("messaging_participants.participant_type").eq(participant.kind.clone())
                & col("messaging_participants.participant_id").eq(id),
        )
    }

    /// Those who never marked the thread read (the PHP `unread` scope).
    #[must_use]
    pub fn unread() -> Condition {
        col("messaging_participants.read_at").is_null()
    }

    /// Those who have read up to `message`: their pointer message sorts at or after it, or,
    /// once the pointer message is pruned, their `read_at` is not before it was sent (the PHP
    /// `readUpTo` scope).
    #[must_use]
    pub fn read_up_to(message: &Message) -> Condition {
        let Some(sent) = message.created_at else {
            return db::any(Vec::<Condition>::new());
        };
        let pointer = || {
            db::table("messaging_messages as last_read")
                .filter(col("last_read.id").eq(col("messaging_participants.last_read_message_id")))
        };
        let after = col("last_read.created_at").gt(sent)
            | (col("last_read.created_at").eq(sent) & col("last_read.id").ge(message.id));
        let read = db::exists(pointer().filter(after));
        let pruned = col("messaging_participants.last_read_message_id").is_not_null()
            & !db::exists(pointer())
            & col("messaging_participants.read_at").ge(sent);
        read | pruned
    }

    /// The participating model.
    #[must_use]
    pub fn participant(&self) -> ModelRef {
        ModelRef::new(self.participant_type.clone(), self.participant_id)
    }

    /// Whether it left.
    #[must_use]
    pub const fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Its thread (trashed or not, whatever the context).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn find_thread(&self) -> Result<Option<Thread>, MessagesError> {
        Ok(Thread::query().find(self.thread_id).await?)
    }

    /// Marks its thread read through the API (the PHP `markAsRead()`), so a fake sees it.
    ///
    /// # Errors
    ///
    /// When its thread is gone, or as [`MessagesApi::mark_read`](crate::MessagesApi::mark_read).
    pub async fn mark_as_read(&mut self) -> Result<(), MessagesError> {
        let thread = self.find_thread().await?.ok_or(MessagesError::ThreadMissing(self.id))?;
        *self = crate::helper::api()
            .await?
            .mark_read(&thread, &self.participant())
            .await?;
        Ok(())
    }

    /// Whether its thread holds messages it hasn't read.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn has_unread(&self) -> Result<bool, MessagesError> {
        match self.find_thread().await? {
            Some(thread) => Ok(thread.unread_count_for(&self.participant()).await? > 0),
            None => Ok(false),
        }
    }
}

/// Builds participants of a new thread: a `user` with a random key, no role, unread (the PHP
/// `ParticipantFactory`).
#[factory(Participant)]
pub struct ParticipantFactory;

impl ParticipantFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Participant> {
        create!(Participant {
            thread: Thread::factory(),
            participant_type: "user",
            participant_id: keys::fake_host_key(fake),
        })
    }

    /// In `thread`.
    #[must_use]
    pub fn in_thread(self, thread: &Thread) -> Self {
        let id = thread.id;
        self.state(move |participant, _| participant.thread_id(id))
    }

    /// For `model`.
    ///
    /// # Panics
    ///
    /// When the reference has a non-integer key.
    #[must_use]
    pub fn of(self, model: &ModelRef) -> Self {
        let (kind, id) = parts(model);
        self.state(move |participant, _| participant.participant_type(kind.clone()).participant_id(id))
    }

    /// With `role`.
    #[must_use]
    pub fn role(self, role: ParticipantRole) -> Self {
        self.state(move |participant, _| participant.role(Some(role)))
    }

    /// The owner.
    #[must_use]
    pub fn owner(self) -> Self {
        self.role(ParticipantRole::Owner)
    }

    /// Never read.
    #[must_use]
    pub fn unread(self) -> Self {
        self.state(|participant, _| {
            participant
                .read_at(None::<Timestamp>)
                .last_read_message_id(None::<crate::MessagingId>)
        })
    }
}
