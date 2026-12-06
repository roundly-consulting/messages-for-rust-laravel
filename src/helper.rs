//! The facade stand-in (the PHP `Messages` facade): [`messages()`] and the fluent builders and
//! handles over the API. Everything goes through the [`MessagesApi`] in the container, so a fake
//! sees every call.

use std::sync::Arc;

use laravel::container::Inject;
use laravel::pagination::Paginator;
use media_library_for_rust_laravel::data::AddMedia;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Map, Value};

use crate::contract::MessagesApi;
use crate::data::{Listing, MessageEdit, NewMessage, NewParticipant, NewThread, ParticipantRemoval, RoleChange};
use crate::enums::{MessageType, ParticipantRole};
use crate::error::MessagesError;
use crate::models::{Message, Participant, Thread};
use crate::support::context::{self, ResolvesThreadContext};
use crate::support::{channels, keys};

/// The API as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) outside an
/// application, or when the provider isn't registered.
pub async fn api() -> Result<Inject<dyn MessagesApi>, MessagesError> {
    Ok(package_toolkit_for_rust_laravel::app::resolve::<dyn MessagesApi>().await?)
}

/// The package's entry point (the PHP `Messages` facade).
///
/// ```no_run
/// # use messages_for_rust_laravel::{MessagesError, ModelRef, messages};
/// # async fn example(ada: ModelRef, bob: ModelRef) -> Result<(), MessagesError> {
/// let crew = messages().start("Crew").with_participants([ada.clone(), bob.clone()]).create().await?;
/// messages().to(&crew).from(ada.clone()).send("Hello crew!").await?;
/// # Ok(())
/// # }
/// ```
#[must_use]
pub const fn messages() -> Messages {
    Messages
}

/// The facade stand-in [`messages()`] returns.
#[derive(Debug, Clone, Copy, Default)]
pub struct Messages;

impl Messages {
    /// Starts building a thread named `name`.
    pub fn start(self, name: impl Into<String>) -> PendingThread {
        PendingThread {
            thread: NewThread::named(name),
        }
    }

    /// Starts building an unnamed thread.
    pub fn start_unnamed(self) -> PendingThread {
        PendingThread {
            thread: NewThread::default(),
        }
    }

    /// Starts building a message into `thread`.
    pub fn to(self, thread: &Thread) -> PendingMessage {
        PendingMessage {
            message: NewMessage::new(thread, ""),
            system_key: None,
        }
    }

    /// The direct thread between `first` and `second` (in `context`), started when there is none.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::direct`].
    pub async fn direct(
        self,
        first: &ModelRef,
        second: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError> {
        api().await?.direct(first, second, context).await
    }

    /// Sends `body` into `thread` from `sender` (`None`: no sender, no participation check).
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::send`].
    pub async fn send(self, thread: &Thread, sender: Option<&ModelRef>, body: &str) -> Result<Message, MessagesError> {
        let mut pending = self.to(thread);
        if let Some(sender) = sender {
            pending = pending.from(sender.clone());
        }
        pending.send(body).await
    }

    /// Marks `thread` read for `participant`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::mark_read`].
    pub async fn mark_read(self, thread: &Thread, participant: &ModelRef) -> Result<Participant, MessagesError> {
        api().await?.mark_read(thread, participant).await
    }

    /// How many messages `participant` hasn't read (in `thread`, or in `context`'s threads).
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::unread_count`].
    pub async fn unread_count(
        self,
        participant: &ModelRef,
        thread: Option<&Thread>,
        context: Option<&ModelRef>,
    ) -> Result<u64, MessagesError> {
        api().await?.unread_count(participant, thread, context).await
    }

    /// `participant`'s inbox, one page.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::inbox_for`].
    pub async fn inbox_for(self, participant: &ModelRef, listing: Listing) -> Result<Paginator<Thread>, MessagesError> {
        api().await?.inbox_for(participant, listing).await
    }

    /// The threads `viewer` may see, one page.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::threads`].
    pub async fn threads(
        self,
        viewer: Option<&ModelRef>,
        listing: Listing,
    ) -> Result<Paginator<Thread>, MessagesError> {
        api().await?.threads(viewer, listing).await
    }

    /// A handle on `thread`.
    #[must_use]
    pub fn thread(self, thread: &Thread) -> ThreadHandle {
        ThreadHandle { thread: thread.clone() }
    }

    /// A handle on `message`.
    #[must_use]
    pub fn message(self, message: &Message) -> MessageHandle {
        MessageHandle {
            message: message.clone(),
        }
    }

    /// The broadcast channel names.
    #[must_use]
    pub const fn channels(self) -> ChannelsHandle {
        ChannelsHandle
    }

    /// Deletes messages older than `days` (`MESSAGES_PRUNE_DAYS`), in `thread` only when given.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::prune`].
    pub async fn prune(self, days: Option<i64>, thread: Option<&Thread>) -> Result<u64, MessagesError> {
        api().await?.prune(days, thread).await
    }

    /// Sets the thread context resolver (`None` clears it).
    ///
    /// # Errors
    ///
    /// When the provider isn't registered.
    pub async fn resolve_context_using(
        self,
        resolver: Option<Arc<dyn ResolvesThreadContext>>,
    ) -> Result<(), MessagesError> {
        api().await?.resolve_context_using(resolver).await
    }

    /// The current thread context.
    ///
    /// # Errors
    ///
    /// When the resolver fails.
    pub async fn current_context(self) -> Result<Option<ModelRef>, MessagesError> {
        api().await?.current_context().await
    }

    /// Runs `work` without the thread context limit.
    pub async fn without_context_scope<F: Future>(self, work: F) -> F::Output {
        context::without_context_scope(work).await
    }
}

/// A thread being built (the PHP `PendingThread`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct PendingThread {
    thread: NewThread,
}

impl PendingThread {
    /// Named `name`.
    pub fn named(mut self, name: Option<String>) -> Self {
        self.thread.name = name;
        self
    }

    /// Public.
    pub fn public(mut self) -> Self {
        self.thread.is_public = Some(true);
        self
    }

    /// Private.
    pub fn private(mut self) -> Self {
        self.thread.is_public = Some(false);
        self
    }

    /// Direct.
    pub fn direct(mut self) -> Self {
        self.thread.is_direct = true;
        self
    }

    /// Open to join.
    pub fn everyone_can_join(mut self) -> Self {
        self.thread.everyone_can_join = Some(true);
        self
    }

    /// With exactly `participants` (the first owns a group thread).
    pub fn with_participants(mut self, participants: impl IntoIterator<Item = ModelRef>) -> Self {
        self.thread.participants = participants.into_iter().collect();
        self
    }

    /// With one more participant.
    pub fn with_participant(mut self, participant: ModelRef) -> Self {
        self.thread.participants.push(participant);
        self
    }

    /// In `context`.
    pub fn for_context(mut self, context: ModelRef) -> Self {
        self.thread.context = Some(context);
        self
    }

    /// Starts it.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::start`].
    pub async fn create(self) -> Result<Thread, MessagesError> {
        api().await?.start(self.thread).await
    }
}

/// A message being built (the PHP `PendingMessage`).
#[derive(Debug, Clone)]
#[must_use]
pub struct PendingMessage {
    message: NewMessage,
    system_key: Option<String>,
}

impl PendingMessage {
    /// From `sender`.
    pub fn from(mut self, sender: ModelRef) -> Self {
        self.message.sender = Some(sender);
        self
    }

    /// Without checking that the sender takes part.
    pub fn without_participation_check(mut self) -> Self {
        self.message.require_participation = false;
        self
    }

    /// Of `kind`.
    pub fn of_type(mut self, kind: MessageType) -> Self {
        self.message.kind = kind;
        self
    }

    /// Replying to `message`.
    pub fn replying_to(mut self, message: &Message) -> Self {
        self.message.parent_message_id = Some(message.id);
        self
    }

    /// A system notice: `key` translated with `params`; no sender.
    pub fn as_system(mut self, key: impl Into<String>, params: Map<String, Value>) -> Self {
        self.message.kind = MessageType::System;
        self.message.sender = None;
        self.system_key = Some(key.into());
        self.message.meta.extend(params);
        self
    }

    /// With extra meta.
    pub fn with_meta(mut self, meta: Map<String, Value>) -> Self {
        self.message.meta.extend(meta);
        self
    }

    /// With a draft upload (its token) as an attachment.
    pub fn with_attachment(mut self, token: impl Into<String>) -> Self {
        self.message.attachments.push(token.into());
        self
    }

    /// With draft uploads as attachments.
    pub fn with_attachments(mut self, tokens: impl IntoIterator<Item = String>) -> Self {
        self.message.attachments.extend(tokens);
        self
    }

    /// With a file as an attachment.
    pub fn attach(mut self, upload: AddMedia) -> Self {
        self.message.uploads.push(upload);
        self
    }

    /// Sends it with `body` (a system notice's key when empty).
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::send`].
    pub async fn send(mut self, body: &str) -> Result<Message, MessagesError> {
        self.message.body = match (&self.system_key, body) {
            (Some(key), "") => key.clone(),
            _ => body.to_owned(),
        };
        api().await?.send(self.message).await
    }
}

/// A handle on one thread (the PHP `ThreadHandle`).
#[derive(Debug, Clone)]
pub struct ThreadHandle {
    thread: Thread,
}

impl ThreadHandle {
    /// The thread.
    #[must_use]
    pub const fn model(&self) -> &Thread {
        &self.thread
    }

    /// Renames it, by `by`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::rename`].
    pub async fn rename(&self, name: Option<&str>, by: Option<&ModelRef>) -> Result<Thread, MessagesError> {
        api().await?.rename(&self.thread, name.map(str::to_owned), by).await
    }

    /// Archives it, by `by`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::archive`].
    pub async fn archive(&self, by: Option<&ModelRef>) -> Result<Thread, MessagesError> {
        api().await?.archive(&self.thread, by).await
    }

    /// Marks it read for `participant`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::mark_read`].
    pub async fn mark_read(&self, participant: &ModelRef) -> Result<Participant, MessagesError> {
        api().await?.mark_read(&self.thread, participant).await
    }

    /// Signals that `participant` is typing.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::typing`].
    pub async fn typing(&self, participant: &ModelRef) -> Result<(), MessagesError> {
        api().await?.typing(&self.thread, participant).await
    }

    /// Its messages, newest first, one page.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::messages`].
    pub async fn messages(&self, listing: Listing) -> Result<Paginator<Message>, MessagesError> {
        api().await?.messages(&self.thread, listing).await
    }

    /// Its participants.
    #[must_use]
    pub fn participants(&self) -> ParticipantsHandle {
        ParticipantsHandle {
            thread: self.thread.clone(),
        }
    }

    /// A handle on `message`, one of its own.
    ///
    /// # Errors
    ///
    /// [`MessagesError::MessageInAnotherThread`].
    pub fn message(&self, message: &Message) -> Result<MessageHandle, MessagesError> {
        if message.thread_id != self.thread.id {
            return Err(MessagesError::MessageInAnotherThread(message.id));
        }
        Ok(MessageHandle {
            message: message.clone(),
        })
    }
}

/// A handle on a thread's participants (the PHP `ParticipantsHandle`).
#[derive(Debug, Clone)]
pub struct ParticipantsHandle {
    thread: Thread,
}

impl ParticipantsHandle {
    /// Adds `participant` (with `role`, by `by`; themselves = joining).
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::add_participant`].
    pub async fn add(
        &self,
        participant: &ModelRef,
        role: Option<ParticipantRole>,
        by: Option<&ModelRef>,
    ) -> Result<Participant, MessagesError> {
        let mut input = NewParticipant::new(&self.thread, participant.clone());
        input.role = role;
        input.actor = by.cloned();
        api().await?.add_participant(input).await
    }

    /// Removes `participant`, by `by`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::remove_participant`].
    pub async fn remove(&self, participant: &ModelRef, by: Option<&ModelRef>) -> Result<(), MessagesError> {
        api()
            .await?
            .remove_participant(ParticipantRemoval {
                thread: self.thread.clone(),
                participant: participant.clone(),
                actor: by.cloned(),
            })
            .await
    }

    /// `participant` leaves.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::leave`].
    pub async fn leave(&self, participant: &ModelRef) -> Result<(), MessagesError> {
        api().await?.leave(&self.thread, participant).await
    }

    /// Changes `participant`'s role, by `by`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::set_role`].
    pub async fn set_role(
        &self,
        participant: &ModelRef,
        role: ParticipantRole,
        by: Option<&ModelRef>,
    ) -> Result<Participant, MessagesError> {
        api()
            .await?
            .set_role(RoleChange {
                thread: self.thread.clone(),
                participant: participant.clone(),
                role,
                actor: by.cloned(),
            })
            .await
    }

    /// Hands ownership from `from` to `to`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::transfer_ownership`].
    pub async fn transfer_ownership(&self, from: &ModelRef, to: &ModelRef) -> Result<Participant, MessagesError> {
        api().await?.transfer_ownership(&self.thread, from, to).await
    }

    /// The model behind a participation row of this thread.
    ///
    /// # Errors
    ///
    /// [`MessagesError::ParticipantInAnotherThread`].
    pub fn resolve(&self, participant: &Participant) -> Result<ModelRef, MessagesError> {
        if participant.thread_id != self.thread.id {
            return Err(MessagesError::ParticipantInAnotherThread(participant.id));
        }
        Ok(participant.participant())
    }
}

/// A handle on one message (the PHP `MessageHandle`).
#[derive(Debug, Clone)]
pub struct MessageHandle {
    message: Message,
}

impl MessageHandle {
    /// The message.
    #[must_use]
    pub const fn model(&self) -> &Message {
        &self.message
    }

    /// Edits it to `body`, by `by`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::edit`].
    pub async fn edit(&self, body: &str, by: Option<&ModelRef>) -> Result<Message, MessagesError> {
        api()
            .await?
            .edit(MessageEdit {
                message: self.message.clone(),
                body: body.to_owned(),
                actor: by.cloned(),
            })
            .await
    }

    /// Unsends it, by `by`.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::delete`].
    pub async fn delete(&self, by: Option<&ModelRef>) -> Result<Message, MessagesError> {
        api().await?.delete(&self.message, by).await
    }
}

/// The broadcast channel names (the PHP `ChannelsHandle`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ChannelsHandle;

impl ChannelsHandle {
    /// `participant`'s own channel (new threads are announced there).
    #[must_use]
    pub fn participant(self, participant: &ModelRef) -> String {
        let id = keys::key(participant).map_or_else(|_| participant.id.to_string(), |id| id.to_string());
        channels::participant(&participant.kind, &id)
    }

    /// `thread`'s channels (messages, participants, typing).
    #[must_use]
    pub fn thread(self, thread: &Thread) -> Vec<String> {
        channels::thread(thread.id)
    }
}
