use laravel::db::col;
use laravel::time::ToSpan as _;

use crate::data::Prune;
use crate::error::MessagesError;
use crate::models::Message;
use crate::support::latest;

/// The longest window honoured (about 19,000 years): longer reaches before the earliest date.
const MAX_DAYS: i64 = 7_000_000;

/// Deletes messages older than a number of days for good, unsent ones too, with their
/// attachments (the PHP `PruneMessages`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PruneMessages;

impl PruneMessages {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Prunes as `input` says; how many messages went.
    ///
    /// # Errors
    ///
    /// [`MessagesError::InvalidPruneWindow`] under a day, a media error, or a database error.
    pub async fn execute(&self, input: Prune) -> Result<u64, MessagesError> {
        if input.days < 1 {
            return Err(MessagesError::InvalidPruneWindow(input.days));
        }
        // Days of 24 hours, as Carbon's `subDays` counts them in UTC. A window reaching before
        // the earliest date prunes nothing.
        let hours = input.days.min(MAX_DAYS) * 24;
        let Ok(cutoff) = laravel::now().timestamp().checked_sub(hours.hours()) else {
            return Ok(0);
        };
        let query = || {
            let query = Message::query().filter(col("messaging_messages.created_at").lt(cutoff));
            match input.thread_id {
                Some(thread_id) => query.filter(Message::in_thread(thread_id)),
                None => query,
            }
        };
        let old = query().get().await?;
        for message in &old {
            crate::media::clear_attachments(message).await?;
        }
        let mut thread_ids: Vec<i64> = old.iter().map(|message| message.thread_id).collect();
        thread_ids.sort_unstable();
        thread_ids.dedup();
        let pruned = query().delete().await?;
        for thread_id in thread_ids {
            latest::sync(thread_id).await?;
        }
        Ok(pruned)
    }
}
