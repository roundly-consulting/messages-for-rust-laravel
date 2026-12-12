//! The trait host models implement to take part in messaging (the PHP `HasMessaging`). Every
//! method goes through [`messages()`](crate::messages), so a fake sees each call.

use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::NewMessage;
use crate::data::NewParticipant;
use crate::data::NewThread;
use crate::error::MessagesError;
use crate::helper::api;
use crate::models::{Message, Participant, Thread};

/// A host model that takes part in threads (a user, a team). Its key is the built host key type
/// ([`HostKey`](crate::HostKey)), like the messaging columns.
pub trait HasMessaging: Model<Key = crate::HostKey> + Send + Sync + 'static {
    /// The model as a participant reference.
    fn messaging_ref(&self) -> ModelRef {
        ModelRef::new(Self::META.morph, *Self::META.key.get(self))
    }

    /// Its current participations.
    fn participations(&self) -> impl Future<Output = Result<Vec<Participant>, MessagesError>> + Send {
        let me = self.messaging_ref();
        async move {
            Ok(Participant::query()
                .filter(Participant::of(&me)?)
                .filter(Participant::kept())
                .order_by(Participant::id)
                .get()
                .await?)
        }
    }

    /// The threads it takes part in (in `context` only, when given), most recently active first.
    fn threads(&self, context: Option<&ModelRef>) -> impl Future<Output = Result<Vec<Thread>, MessagesError>> + Send {
        let me = self.messaging_ref();
        let context = context.cloned();
        async move { api().await?.threads_of(&me, context.as_ref()).await }
    }

    /// Starts a thread named `name` with it and `others` (it owns it), in `context` when given.
    fn start_conversation_with(
        &self,
        others: impl IntoIterator<Item = ModelRef>,
        name: Option<String>,
        context: Option<ModelRef>,
    ) -> impl Future<Output = Result<Thread, MessagesError>> + Send {
        let mut thread = NewThread {
            name,
            participants: vec![self.messaging_ref()],
            context,
            ..NewThread::default()
        };
        thread.participants.extend(others);
        async move { api().await?.start(thread).await }
    }

    /// The direct thread with `other` (in `context`), started when there is none.
    fn conversation_with(
        &self,
        other: &ModelRef,
        context: Option<&ModelRef>,
    ) -> impl Future<Output = Result<Thread, MessagesError>> + Send {
        let me = self.messaging_ref();
        let other = other.clone();
        let context = context.cloned();
        async move { api().await?.direct(&me, &other, context.as_ref()).await }
    }

    /// Sends `body` into `thread`.
    fn send_message_to(
        &self,
        thread: &Thread,
        body: &str,
    ) -> impl Future<Output = Result<Message, MessagesError>> + Send {
        let message = NewMessage::new(thread, body).from(self.messaging_ref());
        async move { api().await?.send(message).await }
    }

    /// Joins `thread` itself (it must be open to join).
    fn join_thread(&self, thread: &Thread) -> impl Future<Output = Result<Participant, MessagesError>> + Send {
        let me = self.messaging_ref();
        let mut input = NewParticipant::new(thread, me.clone());
        input.actor = Some(me);
        async move { api().await?.add_participant(input).await }
    }

    /// Its threads holding messages it hasn't read (in `context` only, when given).
    fn unread_threads(
        &self,
        context: Option<&ModelRef>,
    ) -> impl Future<Output = Result<Vec<Thread>, MessagesError>> + Send {
        let me = self.messaging_ref();
        let context = context.cloned();
        async move {
            let api = api().await?;
            let mut unread = Vec::new();
            for thread in api.threads_of(&me, context.as_ref()).await? {
                if api.unread_count(&me, Some(&thread), None).await? > 0 {
                    unread.push(thread);
                }
            }
            Ok(unread)
        }
    }

    /// How many messages it hasn't read (in `thread`, or in `context`'s threads).
    fn unread_count(
        &self,
        thread: Option<&Thread>,
        context: Option<&ModelRef>,
    ) -> impl Future<Output = Result<u64, MessagesError>> + Send {
        let me = self.messaging_ref();
        let thread = thread.cloned();
        let context = context.cloned();
        async move { api().await?.unread_count(&me, thread.as_ref(), context.as_ref()).await }
    }

    /// Marks `thread` read.
    fn mark_thread_read(&self, thread: &Thread) -> impl Future<Output = Result<Participant, MessagesError>> + Send {
        let me = self.messaging_ref();
        let thread = thread.clone();
        async move { api().await?.mark_read(&thread, &me).await }
    }
}
