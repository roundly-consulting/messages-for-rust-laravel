//! The package's API contract (the PHP `Messages` facade surface).

use std::sync::Arc;

use laravel::pagination::Paginator;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{Listing, MessageEdit, NewMessage, NewParticipant, NewThread, ParticipantRemoval, RoleChange};
use crate::enums::ParticipantRole;
use crate::error::MessagesError;
use crate::models::{Message, Participant, Thread};
use crate::support::context::ResolvesThreadContext;

/// What the package does, as the container holds it: [`MessagesManager`](crate::MessagesManager)
/// in an application, [`MessagesFake`](crate::MessagesFake) in a host's tests. The
/// [`messages()`](crate::messages) handles and the [`HasMessaging`](crate::HasMessaging) trait
/// go through it.
///
/// Every call on a thread first checks it belongs to the current thread context.
#[async_trait]
pub trait MessagesApi: Send + Sync {
    /// Starts a thread.
    async fn start(&self, thread: NewThread) -> Result<Thread, MessagesError>;

    /// The direct thread between `first` and `second` (in `context`), started when there is none.
    async fn direct(
        &self,
        first: &ModelRef,
        second: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError>;

    /// Sends a message.
    async fn send(&self, message: NewMessage) -> Result<Message, MessagesError>;

    /// Marks `thread` read for `participant`.
    async fn mark_read(&self, thread: &Thread, participant: &ModelRef) -> Result<Participant, MessagesError>;

    /// How many messages `participant` hasn't read: in `thread`, or in the threads of `context`,
    /// or everywhere.
    async fn unread_count(
        &self,
        participant: &ModelRef,
        thread: Option<&Thread>,
        context: Option<&ModelRef>,
    ) -> Result<u64, MessagesError>;

    /// `participant`'s threads, most recently active first.
    async fn inbox_for(&self, participant: &ModelRef, listing: Listing) -> Result<Paginator<Thread>, MessagesError>;

    /// Every thread `participant` takes part in (in `context` only, when given), most recently
    /// active first.
    async fn threads_of(
        &self,
        participant: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<Vec<Thread>, MessagesError>;

    /// The threads `viewer` may see (public ones, and theirs), most recently active first.
    async fn threads(&self, viewer: Option<&ModelRef>, listing: Listing) -> Result<Paginator<Thread>, MessagesError>;

    /// `thread`'s messages that aren't unsent, newest first.
    async fn messages(&self, thread: &Thread, listing: Listing) -> Result<Paginator<Message>, MessagesError>;

    /// Renames `thread`.
    async fn rename(
        &self,
        thread: &Thread,
        name: Option<String>,
        by: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError>;

    /// Archives `thread`.
    async fn archive(&self, thread: &Thread, by: Option<&ModelRef>) -> Result<Thread, MessagesError>;

    /// Signals that `participant` is typing in `thread`.
    async fn typing(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError>;

    /// Adds a participant (or lets them join).
    async fn add_participant(&self, participant: NewParticipant) -> Result<Participant, MessagesError>;

    /// Removes a participant.
    async fn remove_participant(&self, removal: ParticipantRemoval) -> Result<(), MessagesError>;

    /// `participant` leaves `thread`.
    async fn leave(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError>;

    /// Changes a participant's role.
    async fn set_role(&self, change: RoleChange) -> Result<Participant, MessagesError>;

    /// Hands `thread`'s ownership from `from` to `to`.
    async fn transfer_ownership(
        &self,
        thread: &Thread,
        from: &ModelRef,
        to: &ModelRef,
    ) -> Result<Participant, MessagesError>;

    /// Edits a message.
    async fn edit(&self, edit: MessageEdit) -> Result<Message, MessagesError>;

    /// Unsends a message.
    async fn delete(&self, message: &Message, by: Option<&ModelRef>) -> Result<Message, MessagesError>;

    /// Deletes messages older than `days` (`MESSAGES_PRUNE_DAYS` when `None`), in `thread` only
    /// when given; how many went.
    async fn prune(&self, days: Option<i64>, thread: Option<&Thread>) -> Result<u64, MessagesError>;

    /// Sets the thread context resolver at runtime (`None` clears it); it takes precedence over
    /// one registered in the container.
    async fn resolve_context_using(
        &self,
        resolver: Option<Arc<dyn ResolvesThreadContext>>,
    ) -> Result<(), MessagesError>;

    /// The current thread context.
    async fn current_context(&self) -> Result<Option<ModelRef>, MessagesError>;

    /// `participant`'s role in `thread`.
    async fn role_of(&self, thread: &Thread, participant: &ModelRef) -> Result<Option<ParticipantRole>, MessagesError>;
}
