use laravel::db::{self, col};
use laravel::time::ToSpan as _;

use crate::config::MessagesConfig;
use crate::data::Prune;
use crate::error::MessagesError;
use crate::models::Message;
use crate::support::latest;

/// The longest window honoured (about 19,000 years): longer reaches before the earliest date.
const MAX_DAYS: i64 = 7_000_000;

/// Messages read per page while clearing attachments (the PHP `each()` chunk).
const PAGE: u64 = 1_000;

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
            let query = db::table("messaging_messages").filter(col("messaging_messages.created_at").lt(cutoff));
            match input.thread_id {
                Some(thread_id) => query.filter(Message::in_thread(thread_id)),
                None => query,
            }
        };
        // Keys only, a page at a time (the PHP `each()` + `distinct()->pluck()`): a first prune of
        // a large table never holds every message in memory. Keyset pages on the key itself (UUID v7
        // and ULID keys are time-ordered too), by hand rather than with `chunk_by_id`, which has no
        // guard against a cursor that doesn't move past a page.
        if MessagesConfig::current().cleanup_on_force_delete {
            let mut after: Option<crate::MessagingId> = None;
            loop {
                let page = match after {
                    Some(last) => query().filter(col("messaging_messages.id").gt(last)),
                    None => query(),
                };
                let ids: Vec<crate::MessagingId> = page
                    .select([col("messaging_messages.id")])
                    .order_by(col("messaging_messages.id").asc())
                    .limit(PAGE)
                    .pluck("id")
                    .await?;
                let Some(last) = ids.last().copied() else {
                    break;
                };
                // A key at or before the cursor means the next page would repeat this one forever:
                // ULIDs bind lower case (PHP's `HasUlids`), and a table that still mixes in
                // upper-case keys an older build wrote doesn't sort by time under byte order.
                if let Some(after) = after
                    && ids.iter().any(|id| *id <= after)
                {
                    return Err(laravel::Error::msg(format!(
                        "Paging [messaging_messages] stopped: the keys did not move past [{after}]. ULID keys must be stored lower case."
                    ))
                    .into());
                }
                for id in ids {
                    crate::media::clear_attachments_of(Message::model_ref_of(id)).await?;
                }
                after = Some(last);
            }
        }
        let thread_ids: Vec<crate::MessagingId> = query()
            .select([col("messaging_messages.thread_id")])
            .distinct()
            .pluck("thread_id")
            .await?;
        let pruned = if db::default_connection()?.driver() == db::Driver::Sqlite {
            // Laravel Rust 0.3 counts SQLite's foreign-key actions (a reply's `parent_message_id`
            // set to null) as affected rows; PHP's PDO counts the deleted messages only. Count
            // them in the delete's transaction instead.
            Box::pin(db::transaction(async |_| {
                let pruned = query().count().await?;
                query().delete().await?;
                Ok(pruned)
            }))
            .await?
        } else {
            query().delete().await?
        };
        for thread_id in thread_ids {
            latest::sync(thread_id).await?;
        }
        Ok(pruned)
    }
}
