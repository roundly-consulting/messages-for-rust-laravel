//! The contract's implementation: thin methods that guard the thread context, then run an action
//! or a read.

use std::sync::Arc;

use laravel::pagination::Paginator;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::{
    AddParticipant, ArchiveThread, DeleteMessage, EditMessage, FindOrCreateDirectThread, LeaveThread, MarkRead,
    PruneMessages, RemoveParticipant, RenameThread, SendMessage, SetParticipantRole, SignalTyping, StartThread,
    TransferOwnership,
};
use crate::config::MessagesConfig;
use crate::contract::MessagesApi;
use crate::data::{Listing, MessageEdit, NewMessage, NewParticipant, NewThread, ParticipantRemoval, Prune, RoleChange};
use crate::enums::ParticipantRole;
use crate::error::MessagesError;
use crate::models::{Message, Participant, Thread};
use crate::support::context::{self, ResolvesThreadContext, ThreadContext};
use crate::support::{keys, reads};

/// The package's API (the PHP `MessagesManager`).
#[derive(Debug, Clone, Copy, Default)]
pub struct MessagesManager;

impl MessagesManager {
    /// [`MessagesApi::direct`], telling whether the thread was started now.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::direct`].
    pub async fn find_or_create_direct(
        &self,
        first: &ModelRef,
        second: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<(Thread, bool), MessagesError> {
        Box::pin(FindOrCreateDirectThread::new().execute(first, second, context)).await
    }

    /// [`MessagesApi::add_participant`], telling whether the participation is new.
    ///
    /// # Errors
    ///
    /// As [`MessagesApi::add_participant`].
    pub async fn add(&self, participant: NewParticipant) -> Result<(Participant, bool), MessagesError> {
        context::guard(&participant.thread).await?;
        AddParticipant::new().execute(participant).await
    }
}

#[async_trait]
impl MessagesApi for MessagesManager {
    async fn start(&self, thread: NewThread) -> Result<Thread, MessagesError> {
        Box::pin(StartThread::new().execute(thread)).await
    }

    async fn direct(
        &self,
        first: &ModelRef,
        second: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError> {
        Ok(Box::pin(self.find_or_create_direct(first, second, context)).await?.0)
    }

    async fn send(&self, message: NewMessage) -> Result<Message, MessagesError> {
        context::guard(&message.thread).await?;
        SendMessage::new().execute(message).await
    }

    async fn mark_read(&self, thread: &Thread, participant: &ModelRef) -> Result<Participant, MessagesError> {
        context::guard(thread).await?;
        MarkRead::new().execute(thread, participant).await
    }

    async fn unread_count(
        &self,
        participant: &ModelRef,
        thread: Option<&Thread>,
        context: Option<&ModelRef>,
    ) -> Result<u64, MessagesError> {
        let participant = keys::normalise(participant)?;
        if let Some(thread) = thread {
            context::guard(thread).await?;
            return reads::unread_count(&participant, Some(thread.id), None).await;
        }
        reads::unread_count(&participant, None, context).await
    }

    async fn inbox_for(&self, participant: &ModelRef, listing: Listing) -> Result<Paginator<Thread>, MessagesError> {
        let participant = keys::normalise(participant)?;
        let mut query = Thread::query()
            .filter(Thread::kept())
            .filter(context::scope().await?)
            .filter(Thread::with_participant(&participant)?);
        if let Some(only) = &listing.context {
            query = query.filter(Thread::for_context(only)?);
        }
        Ok(query
            .order_by(Thread::last_activity_at.desc())
            .order_by(Thread::id.desc())
            .paginate(listing.per_page)
            .page(listing.page)
            .page_name(listing.page_name)
            .await?)
    }

    async fn threads_of(
        &self,
        participant: &ModelRef,
        context: Option<&ModelRef>,
    ) -> Result<Vec<Thread>, MessagesError> {
        let participant = keys::normalise(participant)?;
        let mut query = Thread::query()
            .filter(Thread::kept())
            .filter(context::scope().await?)
            .filter(Thread::with_participant(&participant)?);
        if let Some(only) = context {
            query = query.filter(Thread::for_context(only)?);
        }
        Ok(query
            .order_by(Thread::last_activity_at.desc())
            .order_by(Thread::id.desc())
            .get()
            .await?)
    }

    async fn threads(&self, viewer: Option<&ModelRef>, listing: Listing) -> Result<Paginator<Thread>, MessagesError> {
        let viewer = viewer.map(keys::normalise).transpose()?;
        let mut query = Thread::query()
            .filter(Thread::kept())
            .filter(context::scope().await?)
            .filter(Thread::visible_to(viewer.as_ref())?);
        if let Some(only) = &listing.context {
            query = query.filter(Thread::for_context(only)?);
        }
        Ok(query
            .order_by(Thread::last_activity_at.desc())
            .order_by(Thread::id.desc())
            .paginate(listing.per_page)
            .page(listing.page)
            .page_name(listing.page_name)
            .await?)
    }

    async fn messages(&self, thread: &Thread, listing: Listing) -> Result<Paginator<Message>, MessagesError> {
        context::guard(thread).await?;
        Ok(Message::query()
            .filter(Message::in_thread(thread.id))
            .filter(Message::kept())
            .order_by(Message::created_at.desc())
            .order_by(Message::id.desc())
            .paginate(listing.per_page)
            .page(listing.page)
            .page_name(listing.page_name)
            .await?)
    }

    async fn rename(
        &self,
        thread: &Thread,
        name: Option<String>,
        by: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError> {
        context::guard(thread).await?;
        RenameThread::new().execute(thread, name, by).await
    }

    async fn archive(&self, thread: &Thread, by: Option<&ModelRef>) -> Result<Thread, MessagesError> {
        context::guard(thread).await?;
        ArchiveThread::new().execute(thread, by).await
    }

    async fn typing(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError> {
        context::guard(thread).await?;
        SignalTyping::new().execute(thread, participant).await
    }

    async fn add_participant(&self, participant: NewParticipant) -> Result<Participant, MessagesError> {
        Ok(self.add(participant).await?.0)
    }

    async fn remove_participant(&self, removal: ParticipantRemoval) -> Result<(), MessagesError> {
        context::guard(&removal.thread).await?;
        RemoveParticipant::new().execute(removal).await
    }

    async fn leave(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError> {
        context::guard(thread).await?;
        LeaveThread::new().execute(thread, participant).await
    }

    async fn set_role(&self, change: RoleChange) -> Result<Participant, MessagesError> {
        context::guard(&change.thread).await?;
        SetParticipantRole::new().execute(change).await
    }

    async fn transfer_ownership(
        &self,
        thread: &Thread,
        from: &ModelRef,
        to: &ModelRef,
    ) -> Result<Participant, MessagesError> {
        context::guard(thread).await?;
        TransferOwnership::new().execute(thread, from, to).await
    }

    async fn edit(&self, edit: MessageEdit) -> Result<Message, MessagesError> {
        context::guard_thread_id(edit.message.thread_id).await?;
        EditMessage::new().execute(edit).await
    }

    async fn delete(&self, message: &Message, by: Option<&ModelRef>) -> Result<Message, MessagesError> {
        context::guard_thread_id(message.thread_id).await?;
        DeleteMessage::new().execute(message, by).await
    }

    async fn prune(&self, days: Option<i64>, thread: Option<&Thread>) -> Result<u64, MessagesError> {
        if let Some(thread) = thread {
            context::guard(thread).await?;
        }
        let days = days.unwrap_or_else(|| i64::try_from(MessagesConfig::current().prune_days()).unwrap_or(i64::MAX));
        PruneMessages::new()
            .execute(Prune {
                days,
                thread_id: thread.map(|thread| thread.id),
            })
            .await
    }

    async fn resolve_context_using(
        &self,
        resolver: Option<Arc<dyn ResolvesThreadContext>>,
    ) -> Result<(), MessagesError> {
        package_toolkit_for_rust_laravel::app::resolve::<ThreadContext>()
            .await?
            .set(resolver);
        Ok(())
    }

    async fn current_context(&self) -> Result<Option<ModelRef>, MessagesError> {
        context::current().await
    }

    async fn role_of(&self, thread: &Thread, participant: &ModelRef) -> Result<Option<ParticipantRole>, MessagesError> {
        let participant = keys::normalise(participant)?;
        Ok(reads::participation(thread.id, &participant)
            .await?
            .and_then(|row| row.role))
    }
}
