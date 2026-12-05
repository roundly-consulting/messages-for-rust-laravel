//! Who may do what in a thread (the PHP `MessagingPermissions`). Roles are enforced only when
//! `MESSAGES_PERMISSIONS` is on, and never in a direct thread.

use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::config::MessagesConfig;
use crate::enums::ParticipantRole;
use crate::error::{Action, MessagesError};
use crate::models::{Message, Participant, Thread};
use crate::support::reads;

/// Whether roles count in `thread`.
pub(crate) fn enforces(thread: &Thread) -> bool {
    MessagesConfig::current().permissions && !thread.is_direct
}

/// Whether `actor` may manage `thread`: a participant, and an owner or admin where roles count.
pub(crate) async fn can_manage(thread: &Thread, actor: &ModelRef) -> Result<bool, MessagesError> {
    let Some(participation) = reads::participation(thread.id, actor).await? else {
        return Ok(false);
    };
    Ok(!enforces(thread) || participation.role.is_some_and(ParticipantRole::can_manage))
}

/// Whether `actor` may remove `target`: they manage the thread and outrank them.
pub(crate) async fn can_remove(thread: &Thread, actor: &ModelRef, target: &Participant) -> Result<bool, MessagesError> {
    if !can_manage(thread, actor).await? {
        return Ok(false);
    }
    if !enforces(thread) {
        return Ok(true);
    }
    let role = reads::participation(thread.id, actor)
        .await?
        .and_then(|participation| participation.role);
    Ok(role.is_some_and(|role| role.outranks(target.role.unwrap_or(ParticipantRole::Member))))
}

/// Whether `actor` is the owner, or a peer where roles don't count.
async fn is_owner_or_peer(thread: &Thread, actor: &ModelRef) -> Result<bool, MessagesError> {
    let Some(participation) = reads::participation(thread.id, actor).await? else {
        return Ok(false);
    };
    Ok(!enforces(thread) || participation.role.is_some_and(ParticipantRole::is_owner))
}

/// Refuses an actor who can't manage `thread`.
pub(crate) async fn authorize_manage(thread: &Thread, actor: &ModelRef, action: Action) -> Result<(), MessagesError> {
    if can_manage(thread, actor).await? {
        return Ok(());
    }
    Err(MessagesError::RequiresRole {
        actor: actor.clone(),
        role: ParticipantRole::Admin,
        action,
    })
}

/// Refuses an actor who can't remove `target`.
pub(crate) async fn authorize_remove(
    thread: &Thread,
    actor: &ModelRef,
    target: &Participant,
) -> Result<(), MessagesError> {
    if can_remove(thread, actor, target).await? {
        return Ok(());
    }
    Err(MessagesError::Unauthorized {
        actor: actor.clone(),
        action: Action::RemoveParticipant,
    })
}

/// Refuses an actor who can't change roles or hand ownership on.
pub(crate) async fn authorize_owner(thread: &Thread, actor: &ModelRef, action: Action) -> Result<(), MessagesError> {
    if is_owner_or_peer(thread, actor).await? {
        return Ok(());
    }
    Err(MessagesError::RequiresRole {
        actor: actor.clone(),
        role: ParticipantRole::Owner,
        action,
    })
}

/// Refuses an actor who can't unsend `message`: its author while they take part, else a manager.
pub(crate) async fn authorize_delete(
    thread: &Thread,
    actor: &ModelRef,
    message: &Message,
) -> Result<(), MessagesError> {
    let allowed = if message.is_sent_by(actor) {
        reads::participates(thread.id, actor).await?
    } else {
        can_manage(thread, actor).await?
    };
    if allowed {
        return Ok(());
    }
    Err(MessagesError::Unauthorized {
        actor: actor.clone(),
        action: Action::DeleteMessage,
    })
}

/// Refuses an actor who can't edit `message`: only its author, while they take part in its
/// (visible) thread.
pub(crate) async fn authorize_edit(message: &Message, actor: &ModelRef) -> Result<(), MessagesError> {
    let allowed = message.is_sent_by(actor)
        && match reads::scoped_thread(message.thread_id).await? {
            Some(thread) => reads::participates(thread.id, actor).await?,
            None => false,
        };
    if allowed {
        return Ok(());
    }
    Err(MessagesError::Unauthorized {
        actor: actor.clone(),
        action: Action::EditMessage,
    })
}
