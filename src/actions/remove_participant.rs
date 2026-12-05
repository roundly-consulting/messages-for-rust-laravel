use laravel::db::{self, col};
use laravel::model::update;

use crate::actions::SendMessage;
use crate::actions::add_participant::system_notice;
use crate::actions::send_message::{lock, touch};
use crate::data::ParticipantRemoval;
use crate::enums::ParticipantRole;
use crate::error::{Action, MessagesError, framework};
use crate::events::ParticipantLeft;
use crate::models::{Participant, Thread};
use crate::support::{keys, permissions, reads, time};

/// Removes a participant from a thread, or lets them leave (the PHP `RemoveParticipant`). The
/// owner of a group thread hands ownership on before leaving others behind.
#[derive(Debug, Clone, Copy, Default)]
pub struct RemoveParticipant {
    send: SendMessage,
}

impl RemoveParticipant {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            send: SendMessage::new(),
        }
    }

    /// Removes `input.participant`.
    ///
    /// # Errors
    ///
    /// A permission error for an actor who may not remove them,
    /// [`MessagesError::NotAParticipant`], [`MessagesError::OwnerMustTransferFirst`], or a
    /// database error.
    pub async fn execute(&self, input: ParticipantRemoval) -> Result<(), MessagesError> {
        let participant = keys::normalise(&input.participant)?;
        let actor = input.actor.as_ref().map(keys::normalise).transpose()?;
        let removes_other = actor.as_ref().filter(|actor| !keys::same(actor, &participant)).cloned();
        if let Some(actor) = &removes_other {
            permissions::authorize_manage(&input.thread, actor, Action::RemoveParticipants).await?;
        }
        {
            let thread = input.thread.clone();
            let participant = participant.clone();
            db::transaction(async move |_tx| {
                remove(&thread, &participant, removes_other.as_ref())
                    .await
                    .map_err(framework)
            })
            .await
            .map_err(MessagesError::lift)?;
        }
        touch(input.thread.id).await?;
        ParticipantLeft {
            thread: input.thread.clone(),
            participant: participant.clone(),
        }
        .dispatch()
        .await?;
        system_notice(
            &self.send,
            &input.thread,
            &participant,
            "messages::messages.system.participant_left",
        )
        .await
    }
}

async fn remove(
    thread: &Thread,
    participant: &crate::ModelRef,
    removed_by: Option<&crate::ModelRef>,
) -> Result<(), MessagesError> {
    lock(thread.id).await?;
    let Some(mut row) = reads::participation(thread.id, participant).await? else {
        return Err(MessagesError::NotAParticipant(participant.clone()));
    };
    if let Some(actor) = removed_by {
        permissions::authorize_remove(thread, actor, &row).await?;
    }
    if !thread.is_direct && row.role == Some(ParticipantRole::Owner) {
        let others_remain = Participant::query()
            .filter(Participant::in_thread(thread.id))
            .filter(Participant::kept())
            .filter(col("messaging_participants.id").ne(row.id))
            .exists()
            .await?;
        if others_remain {
            return Err(MessagesError::OwnerMustTransferFirst);
        }
    }
    update!(row {
        deleted_at: Some(time::now())
    })
    .await?;
    Ok(())
}
