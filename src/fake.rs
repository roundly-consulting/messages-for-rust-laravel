//! A recording test double for the API (the PHP `Messages::fake()`).

use std::sync::{Arc, Mutex};

use laravel::pagination::Paginator;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::MessagesApi;
use crate::data::{
    CallResult, Listing, MessageEdit, MessagingCall, NewMessage, NewParticipant, NewThread, ParticipantRemoval,
    RoleChange,
};
use crate::enums::{MessagingOperation, ParticipantRole};
use crate::error::MessagesError;
use crate::manager::MessagesManager;
use crate::models::{Message, Participant, Thread};
use crate::support::context::ResolvesThreadContext;
use crate::support::keys;

/// The package's API for host tests: every call still runs (a Rust fake can't build model
/// instances, so it forwards to the manager) and is recorded as a [`MessagingCall`] once it
/// succeeds, for the `assert_*` helpers. A call the package refuses fails before it is recorded,
/// with the manager's error. Reads (unread counts, lists, the context) answer for real and are
/// not recorded.
///
/// ```no_run
/// # use std::sync::Arc;
/// # use laravel::testing::prelude::*;
/// # use messages_for_rust_laravel::{MessagesApi, MessagesFake, Thread};
/// # fn check(app: &Application, thread: &Thread) {
/// let fake = Arc::new(MessagesFake::new());
/// app.swap_as(fake.clone() as Arc<dyn MessagesApi>);
/// // … run the code under test …
/// fake.assert_sent(Some("Hello"), Some(thread));
/// # }
/// ```
#[derive(Debug, Default)]
pub struct MessagesFake {
    manager: MessagesManager,
    recorded: Mutex<Vec<MessagingCall>>,
}

fn same_thread(recorded: Option<&Thread>, thread: &Thread) -> bool {
    recorded.is_some_and(|recorded| recorded.id == thread.id)
}

fn same_model(recorded: Option<&ModelRef>, model: &ModelRef) -> bool {
    recorded.is_some_and(|recorded| keys::same(recorded, model))
}

impl MessagesFake {
    /// An empty fake.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn record(&self, call: MessagingCall) {
        if let Ok(mut recorded) = self.recorded.lock() {
            recorded.push(call);
        }
    }

    /// Every recorded call, in order; only those of `operation` when given.
    pub fn recorded(&self, operation: Option<MessagingOperation>) -> Vec<MessagingCall> {
        self.recorded.lock().map_or_default(|recorded| {
            recorded
                .iter()
                .filter(|call| operation.is_none_or(|operation| call.operation == operation))
                .cloned()
                .collect()
        })
    }

    fn any(&self, operation: MessagingOperation, matches: impl Fn(&MessagingCall) -> bool) -> bool {
        self.recorded(Some(operation)).iter().any(matches)
    }

    fn count(&self, operation: MessagingOperation) -> usize {
        self.recorded(Some(operation)).len()
    }

    /// The threads started through the API (found direct threads excluded).
    fn created(&self) -> Vec<Thread> {
        self.recorded(None)
            .into_iter()
            .filter(|call| {
                call.operation == MessagingOperation::Start
                    || (call.operation == MessagingOperation::Direct && call.created)
            })
            .filter_map(|call| match call.result {
                CallResult::Thread(thread) => Some(thread),
                _ => None,
            })
            .collect()
    }

    /// The participants added through the API (ones already in excluded).
    fn added(&self) -> Vec<MessagingCall> {
        self.recorded(Some(MessagingOperation::AddParticipant))
            .into_iter()
            .filter(|call| call.created)
            .collect()
    }

    fn removed(&self) -> Vec<MessagingCall> {
        let mut removed = self.recorded(Some(MessagingOperation::RemoveParticipant));
        removed.extend(self.recorded(Some(MessagingOperation::Leave)));
        removed
    }

    /// Asserts a thread was started (named `name`, in `context`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_thread_created(&self, name: Option<&str>, context: Option<&ModelRef>) {
        let found = self.created().iter().any(|thread| {
            name.is_none_or(|name| thread.name.as_deref() == Some(name))
                && context.is_none_or(|context| thread.is_in_context(Some(context)))
        });
        let what = name.map_or_else(|| "a thread".to_owned(), |name| format!("a thread named [{name}]"));
        let place =
            context.map_or_default(|context| format!(" in context [{}:{}]", keys::basename(&context.kind), context.id));
        assert!(found, "Expected {what} to be created{place}, but none was.");
    }

    /// Asserts no thread was started.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_created(&self) {
        let count = self.created().len();
        assert!(count == 0, "Expected no thread to be created, but {count} were.");
    }

    /// Asserts a message was sent (with `body`, to `to`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_sent(&self, body: Option<&str>, to: Option<&Thread>) {
        let found = self.any(MessagingOperation::Send, |call| {
            body.is_none_or(|body| call.text.as_deref() == Some(body))
                && to.is_none_or(|to| same_thread(call.thread.as_ref(), to))
        });
        match body {
            Some(body) => assert!(found, "Expected a message with body [{body}] to be sent."),
            None => assert!(found, "Expected a message to be sent, but none were."),
        }
    }

    /// Asserts exactly `count` messages were sent.
    ///
    /// # Panics
    ///
    /// When another number was.
    #[track_caller]
    pub fn assert_sent_count(&self, count: usize) {
        let sent = self.count(MessagingOperation::Send);
        assert!(
            sent == count,
            "Expected {count} message(s) to be sent, but {sent} were."
        );
    }

    /// Asserts no message was sent.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_sent(&self) {
        let count = self.count(MessagingOperation::Send);
        assert!(count == 0, "Expected no messages to be sent, but {count} were.");
    }

    /// Asserts `thread` was renamed (to `to`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_thread_renamed(&self, thread: &Thread, to: Option<&str>) {
        let found = self.any(MessagingOperation::Rename, |call| {
            same_thread(call.thread.as_ref(), thread) && to.is_none_or(|to| call.text.as_deref() == Some(to))
        });
        match to {
            Some(to) => assert!(found, "Expected the thread to be renamed to [{to}], but it was not."),
            None => assert!(found, "Expected the thread to be renamed, but it was not."),
        }
    }

    /// Asserts no thread was renamed.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_renamed(&self) {
        let count = self.count(MessagingOperation::Rename);
        assert!(count == 0, "Expected no thread to be renamed, but {count} were.");
    }

    /// Asserts `thread` was archived.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_thread_archived(&self, thread: &Thread) {
        let found = self.any(MessagingOperation::Archive, |call| {
            same_thread(call.thread.as_ref(), thread)
        });
        assert!(found, "Expected the thread to be archived, but it was not.");
    }

    /// Asserts no thread was archived.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_archived(&self) {
        let count = self.count(MessagingOperation::Archive);
        assert!(count == 0, "Expected no thread to be archived, but {count} were.");
    }

    /// Asserts `thread` was marked read (by `by`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_marked_read(&self, thread: &Thread, by: Option<&ModelRef>) {
        let found = self.any(MessagingOperation::MarkRead, |call| {
            same_thread(call.thread.as_ref(), thread) && by.is_none_or(|by| same_model(call.participant.as_ref(), by))
        });
        assert!(found, "Expected the thread to be marked read, but it was not.");
    }

    /// Asserts nothing was marked read.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_marked_read(&self) {
        let count = self.count(MessagingOperation::MarkRead);
        assert!(count == 0, "Expected nothing to be marked read, but {count} were.");
    }

    /// Asserts a typing signal on `thread` (by `participant`, when given).
    ///
    /// # Panics
    ///
    /// When there was none.
    #[track_caller]
    pub fn assert_typing(&self, thread: &Thread, participant: Option<&ModelRef>) {
        let found = self.any(MessagingOperation::Typing, |call| {
            same_thread(call.thread.as_ref(), thread)
                && participant.is_none_or(|participant| same_model(call.participant.as_ref(), participant))
        });
        assert!(found, "Expected a typing signal on the thread, but none was sent.");
    }

    /// Asserts no typing signal.
    ///
    /// # Panics
    ///
    /// When there was one.
    #[track_caller]
    pub fn assert_nothing_typing(&self) {
        let count = self.count(MessagingOperation::Typing);
        assert!(count == 0, "Expected no typing signal, but {count} were sent.");
    }

    /// Asserts a participant was added to `thread` (`participant`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_participant_added(&self, thread: &Thread, participant: Option<&ModelRef>) {
        let found = self.added().iter().any(|call| {
            same_thread(call.thread.as_ref(), thread)
                && participant.is_none_or(|participant| same_model(call.participant.as_ref(), participant))
        });
        assert!(found, "Expected a participant to be added to the thread, but none was.");
    }

    /// Asserts no participant was added.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_added(&self) {
        let count = self.added().len();
        assert!(count == 0, "Expected no participant to be added, but {count} were.");
    }

    /// Asserts a participant was removed from (or left) `thread` (`participant`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_participant_removed(&self, thread: &Thread, participant: Option<&ModelRef>) {
        let found = self.removed().iter().any(|call| {
            same_thread(call.thread.as_ref(), thread)
                && participant.is_none_or(|participant| same_model(call.participant.as_ref(), participant))
        });
        assert!(
            found,
            "Expected a participant to be removed from the thread, but none was."
        );
    }

    /// Asserts no participant was removed or left.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_removed(&self) {
        let count = self.removed().len();
        assert!(count == 0, "Expected no participant to be removed, but {count} were.");
    }

    /// Asserts a role changed in `thread` (`participant`'s, to `role`, when given).
    ///
    /// # Panics
    ///
    /// When none did.
    #[track_caller]
    pub fn assert_role_changed(&self, thread: &Thread, participant: Option<&ModelRef>, role: Option<ParticipantRole>) {
        let found = self.any(MessagingOperation::SetRole, |call| {
            same_thread(call.thread.as_ref(), thread)
                && participant.is_none_or(|participant| same_model(call.participant.as_ref(), participant))
                && role.is_none_or(|role| call.role == Some(role))
        });
        assert!(found, "Expected a participant role to change, but none did.");
    }

    /// Asserts no role changed.
    ///
    /// # Panics
    ///
    /// When one did.
    #[track_caller]
    pub fn assert_nothing_role_changed(&self) {
        let count = self.count(MessagingOperation::SetRole);
        assert!(count == 0, "Expected no role to change, but {count} did.");
    }

    /// Asserts `thread`'s ownership was handed on (to `to`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_ownership_transferred(&self, thread: &Thread, to: Option<&ModelRef>) {
        let found = self.any(MessagingOperation::TransferOwnership, |call| {
            same_thread(call.thread.as_ref(), thread) && to.is_none_or(|to| same_model(call.participant.as_ref(), to))
        });
        assert!(
            found,
            "Expected ownership of the thread to be transferred, but it was not."
        );
    }

    /// Asserts no ownership changed hands.
    ///
    /// # Panics
    ///
    /// When some did.
    #[track_caller]
    pub fn assert_nothing_transferred(&self) {
        let count = self.count(MessagingOperation::TransferOwnership);
        assert!(count == 0, "Expected no ownership transfer, but {count} happened.");
    }

    /// Asserts `message` was edited (to `body`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_edited(&self, message: &Message, body: Option<&str>) {
        let found = self.any(MessagingOperation::Edit, |call| {
            call.message.as_ref().is_some_and(|recorded| recorded.id == message.id)
                && body.is_none_or(|body| call.text.as_deref() == Some(body))
        });
        assert!(found, "Expected the message to be edited, but it was not.");
    }

    /// Asserts no message was edited.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_edited(&self) {
        let count = self.count(MessagingOperation::Edit);
        assert!(count == 0, "Expected no message to be edited, but {count} were.");
    }

    /// Asserts `message` was unsent.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_deleted(&self, message: &Message) {
        let found = self.any(MessagingOperation::Delete, |call| {
            call.message.as_ref().is_some_and(|recorded| recorded.id == message.id)
        });
        assert!(found, "Expected the message to be deleted, but it was not.");
    }

    /// Asserts no message was unsent.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_deleted(&self) {
        let count = self.count(MessagingOperation::Delete);
        assert!(count == 0, "Expected no message to be deleted, but {count} were.");
    }

    /// Asserts messages were pruned (older than `days`, when given).
    ///
    /// # Panics
    ///
    /// When they weren't.
    #[track_caller]
    pub fn assert_pruned(&self, days: Option<i64>) {
        let found = self.any(MessagingOperation::Prune, |call| {
            days.is_none_or(|days| call.days == Some(days))
        });
        match days {
            Some(days) => assert!(found, "Expected messages older than {days} day(s) to be pruned."),
            None => assert!(found, "Expected messages to be pruned, but they were not."),
        }
    }

    /// Asserts nothing was pruned.
    ///
    /// # Panics
    ///
    /// When a prune ran.
    #[track_caller]
    pub fn assert_nothing_pruned(&self) {
        let count = self.count(MessagingOperation::Prune);
        assert!(count == 0, "Expected nothing to be pruned, but {count} prune(s) ran.");
    }
}

fn call(operation: MessagingOperation) -> MessagingCall {
    MessagingCall::new(operation)
}

#[async_trait]
impl MessagesApi for MessagesFake {
    async fn start(&self, thread: NewThread) -> Result<Thread, MessagesError> {
        let mut recorded = call(MessagingOperation::Start);
        recorded.text.clone_from(&thread.name);
        recorded.context.clone_from(&thread.context);
        let started = self.manager.start(thread).await?;
        recorded.result = CallResult::Thread(started.clone());
        recorded.thread = Some(started.clone());
        recorded.created = true;
        self.record(recorded);
        Ok(started)
    }

    async fn direct(
        &self,
        first: &ModelRef,
        second: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError> {
        let (thread, created) = Box::pin(self.manager.find_or_create_direct(first, second, context)).await?;
        let mut recorded = call(MessagingOperation::Direct);
        recorded.participant = Some(second.clone());
        recorded.actor = Some(first.clone());
        recorded.context = context.cloned();
        recorded.thread = Some(thread.clone());
        recorded.result = CallResult::Thread(thread.clone());
        recorded.created = created;
        self.record(recorded);
        Ok(thread)
    }

    async fn send(&self, message: NewMessage) -> Result<Message, MessagesError> {
        let mut recorded = call(MessagingOperation::Send);
        recorded.thread = Some(message.thread.clone());
        recorded.participant.clone_from(&message.sender);
        recorded.text = Some(message.body.clone());
        let sent = self.manager.send(message).await?;
        recorded.message = Some(sent.clone());
        recorded.result = CallResult::Message(sent.clone());
        self.record(recorded);
        Ok(sent)
    }

    async fn mark_read(&self, thread: &Thread, participant: &ModelRef) -> Result<Participant, MessagesError> {
        let read = self.manager.mark_read(thread, participant).await?;
        let mut recorded = call(MessagingOperation::MarkRead);
        recorded.thread = Some(thread.clone());
        recorded.participant = Some(participant.clone());
        recorded.result = CallResult::Participant(read.clone());
        self.record(recorded);
        Ok(read)
    }

    async fn unread_count(
        &self,
        participant: &ModelRef,
        thread: Option<&Thread>,
        context: Option<&ModelRef>,
    ) -> Result<u64, MessagesError> {
        self.manager.unread_count(participant, thread, context).await
    }

    async fn inbox_for(&self, participant: &ModelRef, listing: Listing) -> Result<Paginator<Thread>, MessagesError> {
        self.manager.inbox_for(participant, listing).await
    }

    async fn threads_of(
        &self,
        participant: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<Vec<Thread>, MessagesError> {
        self.manager.threads_of(participant, context).await
    }

    async fn threads(&self, viewer: Option<&ModelRef>, listing: Listing) -> Result<Paginator<Thread>, MessagesError> {
        self.manager.threads(viewer, listing).await
    }

    async fn messages(&self, thread: &Thread, listing: Listing) -> Result<Paginator<Message>, MessagesError> {
        self.manager.messages(thread, listing).await
    }

    async fn rename(
        &self,
        thread: &Thread,
        name: Option<String>,
        by: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError> {
        let renamed = self.manager.rename(thread, name.clone(), by).await?;
        let mut recorded = call(MessagingOperation::Rename);
        recorded.thread = Some(thread.clone());
        recorded.actor = by.cloned();
        recorded.text = name;
        recorded.result = CallResult::Thread(renamed.clone());
        self.record(recorded);
        Ok(renamed)
    }

    async fn archive(&self, thread: &Thread, by: Option<&ModelRef>) -> Result<Thread, MessagesError> {
        let archived = self.manager.archive(thread, by).await?;
        let mut recorded = call(MessagingOperation::Archive);
        recorded.thread = Some(thread.clone());
        recorded.actor = by.cloned();
        recorded.result = CallResult::Thread(archived.clone());
        self.record(recorded);
        Ok(archived)
    }

    async fn typing(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError> {
        self.manager.typing(thread, participant).await?;
        let mut recorded = call(MessagingOperation::Typing);
        recorded.thread = Some(thread.clone());
        recorded.participant = Some(participant.clone());
        self.record(recorded);
        Ok(())
    }

    async fn add_participant(&self, participant: NewParticipant) -> Result<Participant, MessagesError> {
        let mut recorded = call(MessagingOperation::AddParticipant);
        recorded.thread = Some(participant.thread.clone());
        recorded.participant = Some(participant.participant.clone());
        recorded.actor.clone_from(&participant.actor);
        recorded.role = participant.role;
        let (added, created) = self.manager.add(participant).await?;
        recorded.result = CallResult::Participant(added.clone());
        recorded.created = created;
        self.record(recorded);
        Ok(added)
    }

    async fn remove_participant(&self, removal: ParticipantRemoval) -> Result<(), MessagesError> {
        let mut recorded = call(MessagingOperation::RemoveParticipant);
        recorded.thread = Some(removal.thread.clone());
        recorded.participant = Some(removal.participant.clone());
        recorded.actor.clone_from(&removal.actor);
        self.manager.remove_participant(removal).await?;
        self.record(recorded);
        Ok(())
    }

    async fn leave(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError> {
        self.manager.leave(thread, participant).await?;
        let mut recorded = call(MessagingOperation::Leave);
        recorded.thread = Some(thread.clone());
        recorded.participant = Some(participant.clone());
        recorded.actor = Some(participant.clone());
        self.record(recorded);
        Ok(())
    }

    async fn set_role(&self, change: RoleChange) -> Result<Participant, MessagesError> {
        let mut recorded = call(MessagingOperation::SetRole);
        recorded.thread = Some(change.thread.clone());
        recorded.participant = Some(change.participant.clone());
        recorded.actor.clone_from(&change.actor);
        recorded.role = Some(change.role);
        let changed = self.manager.set_role(change).await?;
        recorded.result = CallResult::Participant(changed.clone());
        self.record(recorded);
        Ok(changed)
    }

    async fn transfer_ownership(
        &self,
        thread: &Thread,
        from: &ModelRef,
        to: &ModelRef,
    ) -> Result<Participant, MessagesError> {
        let owner = self.manager.transfer_ownership(thread, from, to).await?;
        let mut recorded = call(MessagingOperation::TransferOwnership);
        recorded.thread = Some(thread.clone());
        recorded.participant = Some(to.clone());
        recorded.actor = Some(from.clone());
        recorded.role = Some(ParticipantRole::Owner);
        recorded.result = CallResult::Participant(owner.clone());
        self.record(recorded);
        Ok(owner)
    }

    async fn edit(&self, edit: MessageEdit) -> Result<Message, MessagesError> {
        let mut recorded = call(MessagingOperation::Edit);
        recorded.message = Some(edit.message.clone());
        recorded.actor.clone_from(&edit.actor);
        recorded.text = Some(edit.body.clone());
        let edited = self.manager.edit(edit).await?;
        recorded.result = CallResult::Message(edited.clone());
        self.record(recorded);
        Ok(edited)
    }

    async fn delete(&self, message: &Message, by: Option<&ModelRef>) -> Result<Message, MessagesError> {
        let deleted = self.manager.delete(message, by).await?;
        let mut recorded = call(MessagingOperation::Delete);
        recorded.message = Some(message.clone());
        recorded.actor = by.cloned();
        recorded.result = CallResult::Message(deleted.clone());
        self.record(recorded);
        Ok(deleted)
    }

    async fn prune(&self, days: Option<i64>, thread: Option<&Thread>) -> Result<u64, MessagesError> {
        let pruned = self.manager.prune(days, thread).await?;
        let mut recorded = call(MessagingOperation::Prune);
        recorded.thread = thread.cloned();
        recorded.days = Some(
            days.unwrap_or_else(|| i64::try_from(crate::MessagesConfig::current().prune_days()).unwrap_or(i64::MAX)),
        );
        recorded.result = CallResult::Count(pruned);
        self.record(recorded);
        Ok(pruned)
    }

    async fn resolve_context_using(
        &self,
        resolver: Option<Arc<dyn ResolvesThreadContext>>,
    ) -> Result<(), MessagesError> {
        self.manager.resolve_context_using(resolver).await
    }

    async fn current_context(&self) -> Result<Option<ModelRef>, MessagesError> {
        self.manager.current_context().await
    }

    async fn role_of(&self, thread: &Thread, participant: &ModelRef) -> Result<Option<ParticipantRole>, MessagesError> {
        self.manager.role_of(thread, participant).await
    }
}
