use laravel::db;
use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::send_message::lock;
use crate::enums::ParticipantRole;
use crate::error::{Action, MessagesError, framework};
use crate::models::{Participant, Thread};
use crate::support::{keys, permissions, reads};

/// Hands a group thread's ownership on (the PHP `TransferOwnership`): the owner becomes an admin.
#[derive(Debug, Clone, Copy, Default)]
pub struct TransferOwnership;

impl TransferOwnership {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Moves ownership of `thread` from `current` to `next`; the new owner's participation.
    ///
    /// # Errors
    ///
    /// A permission error, [`MessagesError::DirectThreadHasNoRoles`],
    /// [`MessagesError::NotAParticipant`], [`MessagesError::NotTheOwner`], or a database error.
    pub async fn execute(
        &self,
        thread: &Thread,
        current: &ModelRef,
        next: &ModelRef,
    ) -> Result<Participant, MessagesError> {
        let current = keys::normalise(current)?;
        let next = keys::normalise(next)?;
        permissions::authorize_owner(thread, &current, Action::TransferOwnership).await?;
        if thread.is_direct {
            return Err(MessagesError::DirectThreadHasNoRoles);
        }
        let thread_id = thread.id;
        db::transaction(async move |_tx| transfer(thread_id, &current, &next).await.map_err(framework))
            .await
            .map_err(MessagesError::lift)
    }
}

async fn transfer(thread_id: i64, current: &ModelRef, next: &ModelRef) -> Result<Participant, MessagesError> {
    lock(thread_id).await?;
    let mut owner = participant(thread_id, current).await?;
    let mut successor = participant(thread_id, next).await?;
    if owner.role != Some(ParticipantRole::Owner) {
        return Err(MessagesError::NotTheOwner(current.clone()));
    }
    if owner.id == successor.id {
        return Ok(owner);
    }
    update!(owner {
        role: Some(ParticipantRole::Admin)
    })
    .await?;
    update!(successor {
        role: Some(ParticipantRole::Owner)
    })
    .await?;
    Ok(successor)
}

async fn participant(thread_id: i64, model: &ModelRef) -> Result<Participant, MessagesError> {
    reads::participation(thread_id, model)
        .await?
        .ok_or_else(|| MessagesError::NotAParticipant(model.clone()))
}
