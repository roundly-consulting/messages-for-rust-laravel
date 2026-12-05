use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::MessagesError;
use crate::models::Thread;
use crate::support::{broadcasts, keys, reads};

/// Signals that a participant is typing (the PHP `SignalTyping`): a broadcast only, while
/// `REALTIME_MESSAGES` is on.
#[derive(Debug, Clone, Copy, Default)]
pub struct SignalTyping;

impl SignalTyping {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// `participant` is typing in `thread`.
    ///
    /// # Errors
    ///
    /// [`MessagesError::NotAParticipant`], or a broadcasting error.
    pub async fn execute(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError> {
        let participant = keys::normalise(participant)?;
        if !reads::participates(thread.id, &participant).await? {
            return Err(MessagesError::NotAParticipant(participant));
        }
        if !broadcasts::enabled() {
            return Ok(());
        }
        broadcasts::typing(thread, &participant).await
    }
}
