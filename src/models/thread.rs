use laravel::db::{self, Condition, Expr, col};
use laravel::model::{Faker, IntoCreate, create, factory, model, update};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use sha2::{Digest, Sha256};

use crate::enums::ParticipantRole;
use crate::error::MessagesError;
use crate::models::{Message, Participant};
use crate::support::{keys, preview, reads};

/// A conversation (`messaging_threads`): a named group thread, or a direct thread between two
/// models (`is_direct`, keyed by `direct_key`), optionally inside a context model. Soft-deleted
/// like the PHP twin's: `Thread::query()` sees every row of every context, [`Thread::kept`] is
/// the live-rows filter, and the API's own reads also apply the current thread context.
#[model(table = "messaging_threads", morph = "messaging_thread")]
pub struct Thread {
    /// The key.
    pub id: crate::MessagingId,
    /// The name; `None` for a direct thread.
    pub name: Option<String>,
    /// Whether anyone can see it.
    #[default]
    pub is_public: bool,
    /// Whether anyone can join it themselves.
    #[default]
    pub everyone_can_join: bool,
    /// When something last happened in it (a message, a join, a leave).
    pub last_activity_at: Timestamp,
    /// When it was started.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was trashed.
    pub deleted_at: Option<Timestamp>,
    /// When it was archived.
    pub archived_at: Option<Timestamp>,
    /// Whether it is a direct thread.
    #[default]
    pub is_direct: bool,
    /// A direct thread's pair key (see [`Thread::direct_key_for`]).
    pub direct_key: Option<String>,
    /// The newest kept message, kept up to date by the package.
    pub last_message_id: Option<crate::MessagingId>,
    /// The context's morph name.
    pub context_type: Option<String>,
    /// The context's key.
    pub context_id: Option<crate::HostKey>,
}

fn of_participant(participant: &ModelRef) -> Result<Condition, MessagesError> {
    let id = keys::key(participant)?;
    Ok(db::exists(
        db::table("messaging_participants")
            .filter(col("messaging_participants.thread_id").eq(col("messaging_threads.id")))
            .filter(col("messaging_participants.participant_type").eq(participant.kind.clone()))
            .filter(col("messaging_participants.participant_id").eq(id))
            .filter(col("messaging_participants.deleted_at").is_null()),
    ))
}

fn participant_count() -> Expr {
    db::expr(
        db::table("messaging_participants")
            .select([col("*").count()])
            .filter(col("messaging_participants.thread_id").eq(col("messaging_threads.id")))
            .filter(col("messaging_participants.deleted_at").is_null()),
    )
}

impl Thread {
    /// Rows not trashed (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("messaging_threads.deleted_at").is_null()
    }

    /// The trashed rows only.
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("messaging_threads.deleted_at").is_not_null()
    }

    /// Direct threads (the PHP `direct` scope).
    #[must_use]
    pub fn direct() -> Condition {
        col("messaging_threads.is_direct").eq(true)
    }

    /// Threads `participant` currently takes part in (the PHP `forParticipant` filter).
    ///
    /// # Errors
    ///
    /// A key that is not an integer.
    pub fn with_participant(participant: &ModelRef) -> Result<Condition, MessagesError> {
        of_participant(participant)
    }

    /// Public threads, and those `participant` takes part in (the PHP `visibleTo` scope).
    ///
    /// # Errors
    ///
    /// A key that is not an integer.
    pub fn visible_to(participant: Option<&ModelRef>) -> Result<Condition, MessagesError> {
        let public = col("messaging_threads.is_public").eq(true);
        Ok(match participant {
            Some(participant) => public | of_participant(participant)?,
            None => public,
        })
    }

    /// Direct threads of exactly `first` and `second` (one row for a note to self; the PHP
    /// `between` scope).
    ///
    /// # Errors
    ///
    /// A key that is not an integer.
    pub fn between(first: &ModelRef, second: &ModelRef) -> Result<Condition, MessagesError> {
        let size = if keys::same(first, second) { 1 } else { 2 };
        Ok(Self::direct() & of_participant(first)? & of_participant(second)? & participant_count().eq(size))
    }

    /// Threads in `context` (the PHP `forContext` scope).
    ///
    /// # Errors
    ///
    /// A key that is not an integer.
    pub fn for_context(context: &ModelRef) -> Result<Condition, MessagesError> {
        crate::support::context::in_context(context)
    }

    /// Threads without a context (the PHP `withoutContext` scope).
    #[must_use]
    pub fn without_context() -> Condition {
        col("messaging_threads.context_type").is_null()
    }

    /// The pair key of a direct thread between `first` and `second` (in `context`): each side
    /// as `{length}:{type}:{key}`, sorted and joined with `|`; in a context, `c:` and the SHA-256
    /// of the pair key and the context.
    ///
    /// # Errors
    ///
    /// A key that is not an integer.
    pub fn direct_key_for(
        first: &ModelRef,
        second: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<String, MessagesError> {
        let mut sides = [side(first)?, side(second)?];
        sides.sort();
        let pair = sides.join("|");
        Ok(match context {
            Some(context) => {
                let digest = Sha256::digest(format!("{pair}\n{}", side(context)?).as_bytes());
                format!("c:{}", hex::encode(digest))
            }
            None => pair,
        })
    }

    /// This thread as a host-model reference (`messaging_thread`, its key).
    #[must_use]
    pub fn model_ref(&self) -> ModelRef {
        ModelRef::new(<Self as laravel::model::Model>::META.morph, self.id)
    }

    /// Its context, when it has one.
    #[must_use]
    pub fn context(&self) -> Option<ModelRef> {
        keys::stored(self.context_type.as_ref(), self.context_id)
    }

    /// Whether it belongs to `context` (`None`: whether it has no context).
    #[must_use]
    pub fn is_in_context(&self, context: Option<&ModelRef>) -> bool {
        match context {
            None => self.context_type.is_none(),
            Some(context) => self.context().is_some_and(|own| keys::same(&own, context)),
        }
    }

    /// Whether it is archived.
    #[must_use]
    pub const fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }

    /// Whether it is trashed.
    #[must_use]
    pub const fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Its current participants (who haven't left), oldest first.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn participants(&self) -> Result<Vec<Participant>, MessagesError> {
        Ok(Participant::query()
            .filter(Participant::in_thread(self.id))
            .filter(Participant::kept())
            .order_by(Participant::id)
            .get()
            .await?)
    }

    /// `participant`'s current participation, when they take part.
    ///
    /// # Errors
    ///
    /// A key that is not an integer, or a database error.
    pub async fn participation_of(&self, participant: &ModelRef) -> Result<Option<Participant>, MessagesError> {
        reads::participation(self.id, participant).await
    }

    /// `participant`'s role; `None` when they don't take part or the thread is direct.
    ///
    /// # Errors
    ///
    /// A key that is not an integer, or a database error.
    pub async fn role_of(&self, participant: &ModelRef) -> Result<Option<ParticipantRole>, MessagesError> {
        Ok(self
            .participation_of(participant)
            .await?
            .and_then(|participation| participation.role))
    }

    /// Whether `actor` may manage it: a participant, and an owner or admin where roles count.
    ///
    /// # Errors
    ///
    /// A key that is not an integer, or a database error.
    pub async fn can_manage(&self, actor: &ModelRef) -> Result<bool, MessagesError> {
        crate::support::permissions::can_manage(self, &keys::normalise(actor)?).await
    }

    /// The current participants who have read up to `message`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn seen_by(&self, message: &Message) -> Result<Vec<Participant>, MessagesError> {
        Ok(Participant::query()
            .filter(Participant::in_thread(self.id))
            .filter(Participant::kept())
            .filter(Participant::read_up_to(message))
            .order_by(Participant::id)
            .get()
            .await?)
    }

    /// How many messages `participant` hasn't read here.
    ///
    /// # Errors
    ///
    /// A key that is not an integer, or a database error.
    pub async fn unread_count_for(&self, participant: &ModelRef) -> Result<u64, MessagesError> {
        reads::unread_count(participant, Some(self.id), None).await
    }

    /// The newest kept message.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn latest_message(&self) -> Result<Option<Message>, MessagesError> {
        // The stored pointer, not this instance's: a send moves it in the database, and the
        // caller's thread was loaded before (PHP catches the caller's instance up instead).
        let pointer: Option<Option<crate::MessagingId>> = laravel::db::table("messaging_threads")
            .filter(laravel::db::col("id").eq(self.id))
            .value("last_message_id")
            .await?;
        match pointer.flatten() {
            Some(id) => Ok(Message::query().find(id).await?),
            None => Ok(None),
        }
    }

    /// The newest message's preview.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn latest_message_preview(&self) -> Result<Option<String>, MessagesError> {
        Ok(self.latest_message().await?.map(|message| preview::of(&message)))
    }

    /// Trashes it.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn trash(&mut self) -> Result<(), MessagesError> {
        update!(self {
            deleted_at: Some(laravel::now().timestamp())
        })
        .await?;
        Ok(())
    }

    /// Restores it.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn restore(&mut self) -> Result<(), MessagesError> {
        update!(self { deleted_at: None }).await?;
        Ok(())
    }

    /// Deletes it for good, with its messages and participants.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn force_delete(self) -> Result<(), MessagesError> {
        self.delete().await?;
        Ok(())
    }
}

/// One side of a pair key: `{byte length}:{type}:{key}`.
fn side(model: &ModelRef) -> Result<String, MessagesError> {
    let key = keys::key(model)?;
    Ok(format!("{}:{}:{key}", model.kind.len(), model.kind))
}

/// Builds group threads: named, private, invite only (the PHP `ThreadFactory`).
#[factory(Thread)]
pub struct ThreadFactory;

impl ThreadFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Thread> {
        create!(Thread {
            name: Some(fake.sentence()),
            is_direct: false,
            is_public: false,
            everyone_can_join: false,
            last_activity_at: laravel::now().timestamp(),
        })
    }

    /// Public.
    #[must_use]
    pub fn public(self) -> Self {
        self.state(|thread, _| thread.is_public(true))
    }

    /// Private and invite only.
    #[must_use]
    pub fn private(self) -> Self {
        self.state(|thread, _| thread.is_public(false).everyone_can_join(false))
    }

    /// A direct thread (no name, private).
    #[must_use]
    pub fn direct(self) -> Self {
        self.state(|thread, _| {
            thread
                .name(None::<String>)
                .is_direct(true)
                .is_public(false)
                .everyone_can_join(false)
        })
    }

    /// Public and open to join.
    #[must_use]
    pub fn open(self) -> Self {
        self.state(|thread, _| thread.is_public(true).everyone_can_join(true))
    }
}
