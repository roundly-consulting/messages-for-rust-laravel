//! The thread's newest-message pointer (the PHP `MaintainsThreadLatestMessage`): every message
//! write moves `messaging_threads.last_message_id` to the newest message that isn't unsent.

use laravel::db::{self, col, values};

use crate::error::{MessagesError, framework};
use crate::support::reads;

/// Points `thread_id` at its newest kept message, under the thread's row lock, without model
/// events or a new `updated_at`. Returns the pointer.
pub(crate) async fn sync(thread_id: crate::MessagingId) -> Result<Option<crate::MessagingId>, MessagesError> {
    let latest = db::transaction(async move |_tx| {
        db::table("messaging_threads")
            .filter(col("id").eq(thread_id))
            .lock_for_update()
            .value::<crate::MessagingId>("id")
            .await?;
        let latest = reads::newest_message_id(thread_id, true).await.map_err(framework)?;
        db::table("messaging_threads")
            .filter(col("id").eq(thread_id))
            .update(values! { last_message_id: latest })
            .await?;
        Ok(latest)
    })
    .await?;
    Ok(latest)
}
