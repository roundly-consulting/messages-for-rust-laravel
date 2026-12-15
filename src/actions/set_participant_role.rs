use laravel::model::update;

use crate::actions::send_message::lock;
use crate::data::RoleChange;
use crate::enums::ParticipantRole;
use crate::error::{Action, MessagesError};
use crate::models::Participant;
use crate::support::{committed, keys, permissions, reads};

/// Changes a participant's role (the PHP `SetParticipantRole`): never to or from owner, which
/// changes hands only by transfer.
#[derive(Debug, Clone, Copy, Default)]
pub struct SetParticipantRole;

impl SetParticipantRole {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Applies `input`.
    ///
    /// # Errors
    ///
    /// [`MessagesError::OwnershipOnlyByTransfer`], a permission error,
    /// [`MessagesError::DirectThreadHasNoRoles`], [`MessagesError::NotAParticipant`], or a
    /// database error.
    pub async fn execute(&self, input: RoleChange) -> Result<Participant, MessagesError> {
        if input.role == ParticipantRole::Owner {
            return Err(MessagesError::OwnershipOnlyByTransfer);
        }
        let participant = keys::normalise(&input.participant)?;
        if let Some(actor) = &input.actor {
            let actor = keys::normalise(actor)?;
            permissions::authorize_owner(&input.thread, &actor, Action::ChangeRoles).await?;
        }
        if input.thread.is_direct {
            return Err(MessagesError::DirectThreadHasNoRoles);
        }
        let thread_id = input.thread.id;
        let role = input.role;
        // Read, check and write under the thread's row lock, as a transfer does: a transfer
        // racing this change can't leave the thread without an owner.
        committed::transaction(async move || {
            lock(thread_id).await?;
            let Some(mut row) = reads::participation(thread_id, &participant).await? else {
                return Err(MessagesError::NotAParticipant(participant.clone()));
            };
            if row.role == Some(ParticipantRole::Owner) {
                return Err(MessagesError::OwnershipOnlyByTransfer);
            }
            if row.role != Some(role) {
                update!(row { role: Some(role) }).await?;
            }
            Ok(row)
        })
        .await
    }
}
