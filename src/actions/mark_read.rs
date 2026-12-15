use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::MessagesError;
use crate::events::ThreadRead;
use crate::models::{Participant, Thread};
use crate::support::{committed, keys, reads, time};

/// Marks a thread read for a participant (the PHP `MarkRead`): their pointer moves to the newest
/// message, and `read_at` to now.
#[derive(Debug, Clone, Copy, Default)]
pub struct MarkRead;

impl MarkRead {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Marks `thread` read for `participant`.
    ///
    /// # Errors
    ///
    /// [`MessagesError::NotAParticipant`], or a database error.
    pub async fn execute(&self, thread: &Thread, participant: &ModelRef) -> Result<Participant, MessagesError> {
        let participant = keys::normalise(participant)?;
        let Some(mut row) = reads::participation(thread.id, &participant).await? else {
            return Err(MessagesError::NotAParticipant(participant));
        };
        let latest = reads::newest_message_id(row.thread_id, false).await?;
        update!(row {
            read_at: Some(time::now()),
            last_read_message_id: latest,
        })
        .await?;
        // After the write: a failing host listener is reported, never returned (no retry
        // may store the write twice).
        committed::reported(
            ThreadRead {
                participant: row.clone(),
            }
            .dispatch()
            .await
            .map_err(MessagesError::lift),
        );
        Ok(row)
    }
}
