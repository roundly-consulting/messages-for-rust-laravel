use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::RemoveParticipant;
use crate::data::ParticipantRemoval;
use crate::error::MessagesError;
use crate::models::Thread;

/// A participant leaves a thread (the PHP `LeaveThread`): removing themselves.
#[derive(Debug, Clone, Copy, Default)]
pub struct LeaveThread {
    remove: RemoveParticipant,
}

impl LeaveThread {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            remove: RemoveParticipant::new(),
        }
    }

    /// `participant` leaves `thread`.
    ///
    /// # Errors
    ///
    /// As [`RemoveParticipant::execute`].
    pub async fn execute(&self, thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError> {
        self.remove
            .execute(ParticipantRemoval {
                thread: thread.clone(),
                participant: participant.clone(),
                actor: Some(participant.clone()),
            })
            .await
    }
}
