//! The package's listeners, found by the provider's `app.discover`.
//!
//! The thread pointer moves inside the write's transaction (`at_dispatch`); the broadcasts,
//! notifications and attachment work run once the write commits.

use laravel::event::{Event, listener};
use laravel::model::{Created, Deleted, Updated};

use crate::config::{MessagesConfig, ModelEvent};
use crate::error::framework;
use crate::events::MessageSent;
use crate::models::{Message, Participant};
use crate::support::{broadcasts, latest};

/// A message was written: move its thread's pointer.
#[listener(at_dispatch)]
async fn point_at_created_message(event: Event<Created<Message>>) -> laravel::Result<()> {
    latest::sync(event.model.thread_id).await.map_err(framework)?;
    Ok(())
}

/// A message changed (edited, unsent, restored, moved): move its thread's pointer, and its old
/// thread's when it moved.
#[listener(at_dispatch)]
async fn point_at_updated_message(event: Event<Updated<Message>>) -> laravel::Result<()> {
    latest::sync(event.model.thread_id).await.map_err(framework)?;
    if event.changes.has(Message::thread_id) {
        let old = *event.changes.old(Message::thread_id);
        if old != event.model.thread_id {
            latest::sync(old).await.map_err(framework)?;
        }
    }
    Ok(())
}

/// A message was deleted for good: move its thread's pointer.
#[listener(at_dispatch)]
async fn point_past_deleted_message(event: Event<Deleted<Message>>) -> laravel::Result<()> {
    latest::sync(event.model.thread_id).await.map_err(framework)?;
    Ok(())
}

/// What an update of a soft-deleting model broadcasts: an unsend is `trashed` only, a restore is
/// `updated` and then `restored`, anything else `updated`.
fn update_events(was_trashed: bool, is_trashed: bool) -> &'static [ModelEvent] {
    match (was_trashed, is_trashed) {
        (false, true) => &[ModelEvent::Trashed],
        (true, false) => &[ModelEvent::Updated, ModelEvent::Restored],
        _ => &[ModelEvent::Updated],
    }
}

#[listener]
async fn broadcast_created_message(event: Event<Created<Message>>) -> laravel::Result<()> {
    broadcasts::message(&event.model, ModelEvent::Created)
        .await
        .map_err(framework)
}

#[listener]
async fn broadcast_updated_message(event: Event<Updated<Message>>) -> laravel::Result<()> {
    let was_trashed = if event.changes.has(Message::deleted_at) {
        event.changes.old(Message::deleted_at).is_some()
    } else {
        event.model.trashed()
    };
    for kind in update_events(was_trashed, event.model.trashed()) {
        broadcasts::message(&event.model, *kind).await.map_err(framework)?;
    }
    Ok(())
}

#[listener]
async fn broadcast_deleted_message(event: Event<Deleted<Message>>) -> laravel::Result<()> {
    broadcasts::message(&event.model, ModelEvent::Deleted)
        .await
        .map_err(framework)
}

#[listener]
async fn broadcast_created_participant(event: Event<Created<Participant>>) -> laravel::Result<()> {
    broadcasts::participant(&event.model, ModelEvent::Created)
        .await
        .map_err(framework)
}

#[listener]
async fn broadcast_updated_participant(event: Event<Updated<Participant>>) -> laravel::Result<()> {
    let was_trashed = if event.changes.has(Participant::deleted_at) {
        event.changes.old(Participant::deleted_at).is_some()
    } else {
        event.model.trashed()
    };
    for kind in update_events(was_trashed, event.model.trashed()) {
        broadcasts::participant(&event.model, *kind).await.map_err(framework)?;
    }
    Ok(())
}

#[listener]
async fn broadcast_deleted_participant(event: Event<Deleted<Participant>>) -> laravel::Result<()> {
    broadcasts::participant(&event.model, ModelEvent::Deleted)
        .await
        .map_err(framework)
}

/// A message deleted for good takes its attachments with it
/// (`MESSAGES_MEDIA_CLEANUP_ON_FORCE_DELETE`).
#[listener]
async fn clear_deleted_message_attachments(event: Event<Deleted<Message>>) -> laravel::Result<()> {
    crate::media::clear_attachments(&event.model).await.map_err(framework)
}

/// Notifies the other participants of a new message (`MESSAGES_NOTIFICATIONS`).
#[listener]
async fn notify_participants(event: Event<MessageSent>) -> laravel::Result<()> {
    if !MessagesConfig::current().notifications {
        return Ok(());
    }
    crate::notify::new_message(&event.message).await.map_err(framework)
}

/// Queues the variants of a new message's image attachments (`MESSAGES_MEDIA_WARM_ON_SEND`).
#[listener]
async fn warm_attachment_variants(event: Event<MessageSent>) -> laravel::Result<()> {
    if !MessagesConfig::current().warm_on_send {
        return Ok(());
    }
    crate::media::warm(&event.message).await.map_err(framework)
}
