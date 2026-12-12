//! The model broadcasts (the PHP models' `BroadcastsEvents`): names, channels and payloads.

use package_toolkit_for_rust_laravel::reference::{self, ModelRef};
use serde_json::{Value, json};

use crate::config::{MessagesConfig, ModelEvent};
use crate::error::MessagesError;
use crate::events::{MessagingBroadcast, ParticipantTyping};
use crate::models::{Message, Participant, Thread};
use crate::support::{channels, time};

/// The reference role participants and senders render under.
pub(crate) const PARTICIPANT_ROLE: &str = "messages.participant";

/// Whether broadcasting is on (`REALTIME_MESSAGES`).
pub(crate) fn enabled() -> bool {
    MessagesConfig::current().broadcasting
}

/// `participant` as the host renders it.
pub(crate) async fn render(participant: &ModelRef) -> Result<Value, MessagesError> {
    Ok(reference::render_one(PARTICIPANT_ROLE, participant).await?)
}

fn on_thread(template: &str, thread_id: crate::MessagingId) -> Vec<String> {
    vec![template.replace("{id}", &thread_id.to_string())]
}

async fn send(name: &str, channels: Vec<String>, public: bool, payload: Value) -> Result<(), MessagesError> {
    MessagingBroadcast {
        name: name.to_owned(),
        channels,
        public,
        payload,
    }
    .dispatch()
    .await?;
    Ok(())
}

/// A message's payload: `{id, sender, message, sent_at, updated_at, deleted_at}`.
pub(crate) async fn message_payload(message: &Message) -> Result<Value, MessagesError> {
    let sender = match message.sender() {
        Some(sender) => render(&sender).await?,
        None => Value::Null,
    };
    Ok(json!({
        "id": message.id,
        "sender": sender,
        "message": if message.trashed() { None } else { Some(&message.message) },
        "sent_at": message.created_at.map(time::date_time),
        "updated_at": message.updated_at.map(time::date_time),
        "deleted_at": message.deleted_at.map(time::date_time),
    }))
}

/// A participant's payload: `{id, participant, read_at, joined_at, left_at}`.
pub(crate) async fn participant_payload(participant: &Participant) -> Result<Value, MessagesError> {
    Ok(json!({
        "id": participant.id,
        "participant": render(&participant.participant()).await?,
        "read_at": participant.read_at.map(time::date_time),
        "joined_at": participant.created_at.map(time::date_time),
        "left_at": participant.deleted_at.map(time::date_time),
    }))
}

/// Broadcasts `event` of `message` on its thread's messages channel.
pub(crate) async fn message(message: &Message, event: ModelEvent) -> Result<(), MessagesError> {
    if !enabled() {
        return Ok(());
    }
    let config = MessagesConfig::current();
    let payload = message_payload(message).await?;
    send(
        config.message_event(event),
        on_thread(config.messages_channel(), message.thread_id),
        false,
        payload,
    )
    .await
}

/// Broadcasts `event` of `participant` on its thread's participants channel.
pub(crate) async fn participant(participant: &Participant, event: ModelEvent) -> Result<(), MessagesError> {
    if !enabled() {
        return Ok(());
    }
    let config = MessagesConfig::current();
    let payload = participant_payload(participant).await?;
    send(
        config.participant_event(event),
        on_thread(config.participants_channel(), participant.thread_id),
        false,
        payload,
    )
    .await
}

/// Announces a new thread: on the public channel when it is public, else on each current
/// participant's own channel.
pub(crate) async fn thread_created(thread: &Thread) -> Result<(), MessagesError> {
    if !enabled() {
        return Ok(());
    }
    let config = MessagesConfig::current();
    let payload = json!({
        "id": thread.id,
        "name": thread.name,
        "is_public": thread.is_public,
        "everyone_can_join": thread.everyone_can_join,
    });
    if thread.is_public {
        return send(
            config.thread_created_event(),
            vec![config.thread_public_channel().to_owned()],
            true,
            payload,
        )
        .await;
    }
    let names = thread
        .participants()
        .await?
        .iter()
        .map(|participant| {
            channels::participant(&participant.participant_type, &participant.participant_id.to_string())
        })
        .collect();
    send(config.thread_created_event(), names, false, payload).await
}

/// Signals that `participant` is typing in `thread`.
pub(crate) async fn typing(thread: &Thread, participant: &ModelRef) -> Result<(), MessagesError> {
    let config = MessagesConfig::current();
    let payload = json!({
        "thread_id": thread.id,
        "participant": render(participant).await?,
    });
    ParticipantTyping {
        thread: thread.clone(),
        participant: participant.clone(),
        channel: config.messages_channel().replace("{id}", &thread.id.to_string()),
        name: config.typing_event().to_owned(),
        payload,
    }
    .dispatch()
    .await?;
    Ok(())
}
