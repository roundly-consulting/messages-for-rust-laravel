//! The reads the actions and the API share.

use laravel::db::{self, col};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::MessagesError;
use crate::models::{Message, Participant, Thread};
use crate::support::context;

/// `participant`'s current participation in `thread_id`.
pub(crate) async fn participation(
    thread_id: crate::MessagingId,
    participant: &ModelRef,
) -> Result<Option<Participant>, MessagesError> {
    Ok(Participant::query()
        .filter(Participant::in_thread(thread_id))
        .filter(Participant::of(participant)?)
        .filter(Participant::kept())
        .order_by(Participant::id)
        .first()
        .await?)
}

/// Whether `participant` currently takes part in `thread_id`.
pub(crate) async fn participates(thread_id: crate::MessagingId, participant: &ModelRef) -> Result<bool, MessagesError> {
    Ok(participation(thread_id, participant).await?.is_some())
}

/// The thread `thread_id` as the package sees it: kept, and in the current context (the PHP
/// `$message->thread` relation, under the soft-delete and context scopes).
pub(crate) async fn scoped_thread(thread_id: crate::MessagingId) -> Result<Option<Thread>, MessagesError> {
    Ok(Thread::query()
        .filter(col("messaging_threads.id").eq(thread_id))
        .filter(Thread::kept())
        .filter(context::scope().await?)
        .first()
        .await?)
}

/// The newest message of `thread_id` that isn't unsent, by `(created_at, id)`.
///
/// `locking` (under the thread's row lock) reads with a shared lock on MySQL and MariaDB: their
/// REPEATABLE READ answers a plain read from the transaction's first snapshot, which may miss a
/// message another transaction committed since (PHP `newestMessageIdIn(locking: true)`).
/// PostgreSQL takes a fresh snapshot per statement, so it stays a plain read there.
pub(crate) async fn newest_message_id(
    thread_id: crate::MessagingId,
    locking: bool,
) -> Result<Option<crate::MessagingId>, MessagesError> {
    let mut query = Message::query()
        .filter(Message::in_thread(thread_id))
        .filter(Message::kept())
        .order_by(Message::created_at.desc())
        .order_by(Message::id.desc());
    if locking && snapshot_reads()? {
        query = query.shared_lock();
    }
    Ok(query.value(Message::id).await?)
}

/// Whether the connection's plain reads come from a transaction snapshot (MySQL, MariaDB).
fn snapshot_reads() -> Result<bool, MessagesError> {
    let connection = match <Message as laravel::model::Model>::META.connection {
        Some(name) => laravel::db::connection(name)?,
        None => laravel::db::default_connection()?,
    };
    let driver = connection.driver();
    Ok(matches!(
        driver,
        laravel::db::Driver::MySql | laravel::db::Driver::MariaDb
    ))
}

/// How many messages `participant` hasn't read: in `thread_id`, or across the threads of
/// `in_context`, or everywhere; always within the current thread context.
pub(crate) async fn unread_count(
    participant: &ModelRef,
    thread_id: Option<crate::MessagingId>,
    in_context: Option<&ModelRef>,
) -> Result<u64, MessagesError> {
    let mut threads = db::table("messaging_threads")
        .filter(col("messaging_threads.id").eq(col("messaging_messages.thread_id")))
        .filter(col("messaging_threads.deleted_at").is_null())
        .filter(context::scope().await?);
    if let Some(in_context) = in_context {
        threads = threads.filter(context::in_context(in_context)?);
    }
    let mut query = Message::query()
        .filter(Message::unread_for(participant)?)
        .filter(db::exists(threads));
    if let Some(thread_id) = thread_id {
        query = query.filter(Message::in_thread(thread_id));
    }
    Ok(query.count().await?)
}
