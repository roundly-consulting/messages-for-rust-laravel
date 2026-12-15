use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::{Action, MessagesError};
use crate::events::MessageDeleted;
use crate::models::Message;
use crate::support::{committed, keys, permissions, reads, time};

/// Unsends a message (the PHP `DeleteMessage`): a soft delete. Its author may, while they take
/// part; otherwise a manager of the thread.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteMessage;

impl DeleteMessage {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Unsends `message`, by `actor` (`None` skips the permission checks).
    ///
    /// # Errors
    ///
    /// [`MessagesError::AlreadyDeleted`], a permission error, or a database error.
    pub async fn execute(&self, message: &Message, actor: Option<&ModelRef>) -> Result<Message, MessagesError> {
        if message.trashed() {
            return Err(MessagesError::AlreadyDeleted(message.id));
        }
        if let Some(actor) = actor {
            let actor = keys::normalise(actor)?;
            let Some(thread) = reads::scoped_thread(message.thread_id).await? else {
                return Err(MessagesError::Unauthorized {
                    actor,
                    action: Action::DeleteMessage,
                });
            };
            permissions::authorize_delete(&thread, &actor, message).await?;
        }
        let mut message = message.clone();
        update!(message {
            deleted_at: Some(time::now())
        })
        .await?;
        // After the write: a failing host listener is reported, never returned (no retry
        // may store the write twice).
        committed::reported(
            MessageDeleted {
                message: message.clone(),
            }
            .dispatch()
            .await
            .map_err(MessagesError::lift),
        );
        Ok(message)
    }
}
