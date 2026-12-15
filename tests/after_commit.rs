//! A failure after a write committed (a broadcast, a notification, a host listener) is reported,
//! never returned: the caller must not retry a write that is stored, and the package's own
//! after-write events still fire (the PHP twin queues these, so they never fail the call).

mod common;

use std::sync::Arc;

use laravel::broadcast;
use laravel::event::{self, Event};
use laravel::model::Created;
use laravel::testing::prelude::*;
use messages_for_rust_laravel::{
    Message, MessageDeleted, MessageEdited, MessageSent, Participant, ParticipantJoined, ParticipantLeft,
    ThreadArchived, ThreadCreated, ThreadRead, ThreadRenamed, messages, register_channels,
};
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RenderReference};
use serde_json::{Value, json};

use common::r;

/// A renderer that is down, so every broadcast payload fails.
struct Down;

#[async_trait]
impl RenderReference for Down {
    async fn render(&self, _role: &str, _references: &[ModelRef]) -> laravel::Result<Vec<Value>> {
        Err(laravel::Error::msg("renderer down"))
    }
}

fn realtime() -> Application {
    common::create_with(&[("REALTIME_MESSAGES", "true")])
}

#[laravel::test(app = realtime)]
async fn a_failing_broadcast_never_fails_a_stored_write(app: Application) -> laravel::Result<()> {
    let _recorded = broadcast::fake();
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    app.swap_as(Arc::new(Down) as Arc<dyn RenderReference>);
    let events = event::fake().only::<MessageSent>().only::<ThreadCreated>();

    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    let sent = messages().send(&crew, Some(&ada), "Hello").await?;
    assert_eq!(Message::query().count().await?, 1);
    events.assert_dispatched_times::<MessageSent>(1);
    events.assert_dispatched_times::<ThreadCreated>(1);

    messages().message(&sent).edit("Hello!", Some(&ada)).await?;
    messages()
        .thread(&crew)
        .participants()
        .add(&bob, None, Some(&ada))
        .await?;
    messages().thread(&crew).participants().remove(&bob, Some(&ada)).await?;
    messages().message(&sent).delete(Some(&ada)).await?;
    assert_eq!(Participant::query().count().await?, 2);
    Ok(())
}

async fn host_listener_fails(_event: Event<Created<Message>>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}

fn failing_host_listener() -> Application {
    common::configure()
        .with_events(|events, _| {
            events.listen(host_listener_fails);
        })
        .create()
}

#[laravel::test(app = failing_host_listener)]
async fn a_failing_host_listener_after_the_commit_is_reported(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    let events = event::fake().only::<MessageSent>();

    let sent = messages().send(&crew, Some(&ada), "Hello").await?;

    assert_eq!(sent.message, "Hello");
    assert_eq!(Message::query().count().await?, 1);
    events.assert_dispatched_times::<MessageSent>(1);
    Ok(())
}

async fn fails_sent(_event: Event<MessageSent>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_created(_event: Event<ThreadCreated>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_edited(_event: Event<MessageEdited>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_deleted(_event: Event<MessageDeleted>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_joined(_event: Event<ParticipantJoined>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_left(_event: Event<ParticipantLeft>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_read(_event: Event<ThreadRead>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_renamed(_event: Event<ThreadRenamed>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}
async fn fails_archived(_event: Event<ThreadArchived>) -> laravel::Result<()> {
    Err(laravel::Error::msg("host listener failed"))
}

fn failing_event_listeners() -> Application {
    common::configure()
        .with_events(|events, _| {
            events.listen(fails_sent);
            events.listen(fails_created);
            events.listen(fails_edited);
            events.listen(fails_deleted);
            events.listen(fails_joined);
            events.listen(fails_left);
            events.listen(fails_read);
            events.listen(fails_renamed);
            events.listen(fails_archived);
        })
        .create()
}

#[laravel::test(app = failing_event_listeners)]
async fn a_failing_listener_on_a_package_event_never_fails_a_stored_write(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    let sent = messages().send(&crew, Some(&ada), "Hello").await?;
    assert_eq!(Message::query().count().await?, 1, "stored once, no retry needed");
    messages().message(&sent).edit("Hello!", Some(&ada)).await?;
    messages()
        .thread(&crew)
        .participants()
        .add(&bob, None, Some(&ada))
        .await?;
    messages().thread(&crew).participants().remove(&bob, Some(&ada)).await?;
    messages().mark_read(&crew, &ada).await?;
    messages().thread(&crew).rename(Some("Team"), Some(&ada)).await?;
    messages().thread(&crew).archive(Some(&ada)).await?;
    messages().message(&sent).delete(Some(&ada)).await?;
    Ok(())
}

fn custom_channels() -> Application {
    common::configure_with(&[
        ("REALTIME_MESSAGES", "true"),
        ("BROADCAST_CONNECTION", "reverb"),
        ("REVERB_APP_ID", "app"),
        ("REVERB_APP_KEY", "key"),
        ("REVERB_APP_SECRET", "secret"),
        ("MESSAGES_BROADCASTING_MESSAGES_CHANNEL", "chat.{id}"),
        ("MESSAGES_BROADCASTING_PARTICIPANTS_CHANNEL", "chat.{id}.people"),
        (
            "MESSAGES_BROADCASTING_THREADS_PER_PARTICIPANT_CHANNEL",
            "inbox.{alias}.{id}",
        ),
    ])
    .with_auth(|auth, _| {
        auth.session::<laravel::model::Users<common::Login>>();
    })
    .with_routing(|routing, config| {
        routing.channels(register_channels::<common::Login>(config));
    })
    .create()
}

#[laravel::test(app = custom_channels)]
async fn custom_channel_names_are_authorised(app: Application) -> laravel::Result<()> {
    let _recorded = broadcast::fake();
    let ada_model = common::person(Some("Ada")).await?;
    let eve_model = common::person(Some("Eve")).await?;
    let ada = common::login(&ada_model).await?;
    let eve = common::login(&eve_model).await?;
    let crew = messages()
        .start("Crew")
        .with_participants([r(&ada_model)])
        .create()
        .await?;
    let auth = |channel: String| json!({ "socket_id": "1234.5678", "channel_name": channel });

    for channel in [
        format!("private-chat.{}", crew.id),
        format!("private-chat.{}.people", crew.id),
    ] {
        app.post("/broadcasting/auth")
            .form(auth(channel.clone()))
            .acting_as(&ada)
            .await
            .assert_ok();
        app.post("/broadcasting/auth")
            .form(auth(channel))
            .acting_as(&eve)
            .await
            .assert_forbidden();
    }
    app.post("/broadcasting/auth")
        .form(auth(format!("private-inbox.ContractPerson.{}", ada_model.id)))
        .acting_as(&ada)
        .await
        .assert_ok();
    app.post("/broadcasting/auth")
        .form(auth(format!("private-inbox.ContractPerson.{}", ada_model.id)))
        .acting_as(&eve)
        .await
        .assert_forbidden();
    Ok(())
}

fn notices_with_a_down_renderer() -> Application {
    common::configure_with(&[("MESSAGES_SYSTEM_MESSAGES", "true")])
        .with_services(|app| {
            app.instance_as(Arc::new(Down) as Arc<dyn RenderReference>);
        })
        .create()
}

#[laravel::test(app = notices_with_a_down_renderer)]
async fn a_failing_system_notice_never_fails_a_stored_change(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    messages()
        .thread(&crew)
        .participants()
        .add(&bob, None, Some(&ada))
        .await?;
    assert_eq!(Participant::query().count().await?, 2);
    messages().thread(&crew).participants().remove(&bob, Some(&ada)).await?;
    Ok(())
}
