use laravel::model::create;
use package_toolkit_for_rust_laravel::reference::{self, ModelRef};
use serde_json::Map;

use crate::actions::SendMessage;
use crate::actions::send_message::{lock, touch};
use crate::config::MessagesConfig;
use crate::data::{NewMessage, NewParticipant};
use crate::enums::{MessageType, ParticipantRole};
use crate::error::{Action, MessagesError};
use crate::events::ParticipantJoined;
use crate::models::{Participant, Thread};
use crate::support::{committed, keys, permissions, reads};

/// Adds a participant to a thread, or lets someone join an open one (the PHP `AddParticipant`).
/// Someone already in is returned as they are.
#[derive(Debug, Clone, Copy, Default)]
pub struct AddParticipant {
    send: SendMessage,
}

impl AddParticipant {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            send: SendMessage::new(),
        }
    }

    /// Adds `input.participant`; the participation, and whether it is new.
    ///
    /// # Errors
    ///
    /// [`MessagesError::OwnershipOnlyByTransfer`] for a second owner, a permission error for an
    /// actor who may not add them (or join), [`MessagesError::DirectThreadIsClosed`] for a direct
    /// thread, or a database error.
    pub async fn execute(&self, input: NewParticipant) -> Result<(Participant, bool), MessagesError> {
        let participant = keys::normalise(&input.participant)?;
        let actor = input.actor.as_ref().map(keys::normalise).transpose()?;
        let thread = input.thread.clone();
        let role = input.role;
        let creating = input.creating_thread;
        let (joined, created) = {
            let participant = participant.clone();
            committed::transaction(async move || insert(&thread, &participant, role, actor.as_ref(), creating).await)
                .await?
        };
        if !created {
            return Ok((joined, false));
        }
        touch(input.thread.id).await?;
        // After the write: a failing host listener is reported, never returned (no retry
        // may store the write twice).
        committed::reported(
            ParticipantJoined {
                participant: joined.clone(),
            }
            .dispatch()
            .await
            .map_err(MessagesError::lift),
        );
        // The notice is a write of its own after the join committed: a failure (a host renderer
        // that is down) is reported, so the join isn't retried and the notice isn't lost twice.
        committed::reported(
            self.notice(
                &input.thread,
                &participant,
                "messages::messages.system.participant_joined",
            )
            .await,
        );
        Ok((joined, true))
    }

    /// Writes the `key` notice about `participant` into `thread` (`MESSAGES_SYSTEM_MESSAGES`).
    pub(crate) async fn notice(&self, thread: &Thread, participant: &ModelRef, key: &str) -> Result<(), MessagesError> {
        system_notice(&self.send, thread, participant, key).await
    }
}

/// Writes the `key` notice about `participant` into `thread`, when system messages are on.
pub(crate) async fn system_notice(
    send: &SendMessage,
    thread: &Thread,
    participant: &ModelRef,
    key: &str,
) -> Result<(), MessagesError> {
    if !MessagesConfig::current().system_messages {
        return Ok(());
    }
    let rendered = reference::render_one("messages.participant", participant).await?;
    let mut meta = Map::new();
    meta.insert("participant".to_owned(), rendered);
    let mut message = NewMessage::new(thread, key);
    message.kind = MessageType::System;
    message.meta = meta;
    send.execute(message).await?;
    Ok(())
}

async fn insert(
    thread: &Thread,
    participant: &ModelRef,
    role: Option<ParticipantRole>,
    actor: Option<&ModelRef>,
    creating: bool,
) -> Result<(Participant, bool), MessagesError> {
    lock(thread.id).await?;
    let existing = reads::participation(thread.id, participant).await?;
    authorize(thread, participant, role, actor, existing.is_some()).await?;
    if let Some(existing) = existing {
        return Ok((existing, false));
    }
    if thread.is_direct && !creating {
        return Err(MessagesError::DirectThreadIsClosed);
    }
    let role = if thread.is_direct {
        None
    } else if has_owner(thread).await? {
        Some(role.unwrap_or(ParticipantRole::Member))
    } else {
        Some(ParticipantRole::Owner)
    };
    let created = create!(Participant {
        thread_id: thread.id,
        participant_type: participant.kind.clone(),
        participant_id: keys::key(participant)?,
        role,
    })
    .await?;
    Ok((created, true))
}

async fn authorize(
    thread: &Thread,
    participant: &ModelRef,
    role: Option<ParticipantRole>,
    actor: Option<&ModelRef>,
    already_in: bool,
) -> Result<(), MessagesError> {
    if role == Some(ParticipantRole::Owner) && (actor.is_some() || has_owner(thread).await?) {
        return Err(MessagesError::OwnershipOnlyByTransfer);
    }
    let Some(actor) = actor else {
        return Ok(());
    };
    if keys::same(actor, participant) {
        if already_in {
            return Ok(());
        }
        if !thread.everyone_can_join {
            return Err(MessagesError::Unauthorized {
                actor: actor.clone(),
                action: Action::JoinThread,
            });
        }
    } else {
        permissions::authorize_manage(thread, actor, Action::AddParticipants).await?;
    }
    if role.is_some_and(|role| role != ParticipantRole::Member) {
        permissions::authorize_owner(thread, actor, Action::ChangeRoles).await?;
    }
    Ok(())
}

async fn has_owner(thread: &Thread) -> Result<bool, MessagesError> {
    Ok(Participant::query()
        .filter(Participant::in_thread(thread.id))
        .filter(Participant::kept())
        .filter(Participant::role.eq(Some(ParticipantRole::Owner)))
        .exists()
        .await?)
}
