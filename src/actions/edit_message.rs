use laravel::model::update;

use crate::data::MessageEdit;
use crate::error::MessagesError;
use crate::events::MessageEdited;
use crate::models::Message;
use crate::support::{committed, keys, permissions};

/// Edits a message (the PHP `EditMessage`): only its author, while they take part.
#[derive(Debug, Clone, Copy, Default)]
pub struct EditMessage;

impl EditMessage {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Applies `input`.
    ///
    /// # Errors
    ///
    /// [`MessagesError::AlreadyDeleted`], a permission error, or a database error.
    pub async fn execute(&self, input: MessageEdit) -> Result<Message, MessagesError> {
        if input.message.trashed() {
            return Err(MessagesError::AlreadyDeleted(input.message.id));
        }
        if let Some(actor) = &input.actor {
            permissions::authorize_edit(&input.message, &keys::normalise(actor)?).await?;
        }
        let mut message = input.message;
        if message.message != input.body {
            update!(message { message: input.body }).await?;
        }
        // After the write: a failing host listener is reported, never returned (no retry
        // may store the write twice).
        committed::reported(
            MessageEdited {
                message: message.clone(),
            }
            .dispatch()
            .await
            .map_err(MessagesError::lift),
        );
        Ok(message)
    }
}
