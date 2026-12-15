use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::{Action, MessagesError};
use crate::events::ThreadArchived;
use crate::models::Thread;
use crate::support::{committed, keys, permissions, time};

/// Archives a thread once (the PHP `ArchiveThread`), by a manager.
#[derive(Debug, Clone, Copy, Default)]
pub struct ArchiveThread;

impl ArchiveThread {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Archives `thread`, by `actor` (`None` skips the permission checks).
    ///
    /// # Errors
    ///
    /// A permission error, or a database error.
    pub async fn execute(&self, thread: &Thread, actor: Option<&ModelRef>) -> Result<Thread, MessagesError> {
        if let Some(actor) = actor {
            permissions::authorize_manage(thread, &keys::normalise(actor)?, Action::ArchiveThread).await?;
        }
        let mut thread = thread.clone();
        if thread.archived_at.is_none() {
            update!(thread {
                archived_at: Some(time::now())
            })
            .await?;
            // After the write: a failing host listener is reported, never returned (no retry
            // may store the write twice).
            committed::reported(
                ThreadArchived { thread: thread.clone() }
                    .dispatch()
                    .await
                    .map_err(MessagesError::lift),
            );
        }
        Ok(thread)
    }
}
