//! New-message notifications (the PHP `NewMessageNotification`), delivered by the host.

use std::sync::Arc;

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::Serialize;

use crate::error::MessagesError;
use crate::models::{Message, Participant};
use crate::support::keys;

/// Delivers new-message notifications (`MESSAGES_NOTIFICATIONS`): mail, database rows, push,
/// whatever the host's channels are. Register one when notifications are on, or the application
/// refuses to boot:
///
/// ```no_run
/// # use std::sync::Arc;
/// # use laravel::prelude::*;
/// # use messages_for_rust_laravel::{ModelRef, NewMessageNotification, NotifiesParticipants};
/// # use package_toolkit_for_rust_laravel::async_trait;
/// struct MailNotifier;
///
/// #[async_trait]
/// impl NotifiesParticipants for MailNotifier {
///     async fn notify(&self, recipients: &[ModelRef], notification: &NewMessageNotification) -> laravel::Result<()> {
///         let payload = notification.payload();
///         // … mail `payload` to each of `recipients` …
/// #       let _ = (recipients, payload);
///         Ok(())
///     }
/// }
///
/// let app = Application::configure().with_services(|app| {
///     app.instance_as(Arc::new(MailNotifier) as Arc<dyn NotifiesParticipants>);
/// });
/// # let _ = app;
/// ```
#[async_trait]
pub trait NotifiesParticipants: Send + Sync {
    /// Sends `notification` to `recipients`: the thread's current participants but the sender.
    async fn notify(&self, recipients: &[ModelRef], notification: &NewMessageNotification) -> laravel::Result<()>;
}

/// A new message, for the host's notifier.
#[derive(Debug, Clone)]
pub struct NewMessageNotification {
    /// The message.
    pub message: Message,
}

/// What a new-message notification carries (the PHP `toArray()`): no class name, only the
/// sender's basename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewMessagePayload {
    /// The message.
    pub message_id: crate::MessagingId,
    /// Its thread.
    pub thread_id: crate::MessagingId,
    /// Its preview.
    pub preview: String,
    /// The sender's key; `None` for a system notice.
    pub sender_id: Option<crate::HostKey>,
    /// The sender's type (the basename of its morph name).
    pub sender_type: Option<String>,
}

impl NewMessageNotification {
    /// The notification of `message`.
    #[must_use]
    pub fn new(message: Message) -> Self {
        Self { message }
    }

    /// Its payload.
    #[must_use]
    pub fn payload(&self) -> NewMessagePayload {
        let sender_type = self
            .message
            .sender_type
            .as_deref()
            .filter(|kind| !kind.is_empty())
            .map(|kind| keys::basename(kind).to_owned());
        NewMessagePayload {
            message_id: self.message.id,
            thread_id: self.message.thread_id,
            preview: self.message.preview(),
            sender_id: self.message.sender_id,
            sender_type,
        }
    }
}

/// Notifies everyone in `message`'s thread but its sender.
pub(crate) async fn new_message(message: &Message) -> Result<(), MessagesError> {
    let notifier: Arc<dyn NotifiesParticipants> =
        match package_toolkit_for_rust_laravel::app::resolve::<dyn NotifiesParticipants>().await {
            Ok(notifier) => Arc::from(notifier),
            Err(_) => return Ok(()),
        };
    // A message whose thread is gone (trashed since) notifies nobody, as the PHP relation finds
    // no thread.
    let thread = crate::models::Thread::query()
        .filter(laravel::db::col("messaging_threads.id").eq(message.thread_id))
        .filter(crate::models::Thread::kept())
        .exists()
        .await?;
    if !thread {
        return Ok(());
    }
    let sender = message.sender();
    let recipients: Vec<ModelRef> = Participant::query()
        .filter(Participant::in_thread(message.thread_id))
        .filter(Participant::kept())
        .order_by(Participant::id)
        .get()
        .await?
        .iter()
        .map(Participant::participant)
        .filter(|participant| sender.as_ref().is_none_or(|sender| !keys::same(sender, participant)))
        .collect();
    if recipients.is_empty() {
        return Ok(());
    }
    notifier
        .notify(&recipients, &NewMessageNotification::new(message.clone()))
        .await?;
    Ok(())
}
