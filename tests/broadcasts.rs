//! Realtime: what each write broadcasts, on which channels, and who may listen (the PHP
//! `BroadcastChannelsTest`, `SoftDeleteBroadcastTest` and `ParticipantTypingTest`).

mod common;

use laravel::broadcast;
use laravel::testing::prelude::*;
use messages_for_rust_laravel::{MessagingBroadcast, ParticipantTyping, messages, register_channels};
use serde_json::json;

use common::r;

fn realtime() -> Application {
    common::configure_with(&[
        ("REALTIME_MESSAGES", "true"),
        ("BROADCAST_CONNECTION", "reverb"),
        ("REVERB_APP_ID", "app"),
        ("REVERB_APP_KEY", "key"),
        ("REVERB_APP_SECRET", "secret"),
    ])
    .with_auth(|auth, _| {
        auth.session::<laravel::model::Users<common::Login>>();
    })
    .with_routing(|routing, config| {
        routing.channels(register_channels::<common::Login>(config));
    })
    .create()
}

#[laravel::test(app = realtime)]
async fn writes_broadcast_on_the_thread_channel(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let recorded = broadcast::fake();
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    let channel = format!("private-messaging.thread.{}", crew.id);

    let hello = messages().send(&crew, Some(&ada), "Hello").await?;
    messages().message(&hello).edit("Hello!", Some(&ada)).await?;
    messages().message(&hello).delete(Some(&ada)).await?;
    messages().thread(&crew).typing(&bob).await?;

    let names: Vec<String> = recorded
        .broadcasted::<MessagingBroadcast>()
        .into_iter()
        .map(|sent| sent.name)
        .collect();
    assert!(names.contains(&"messaging.thread.created".to_owned()), "{names:?}");
    assert!(names.contains(&"messaging.message.sent".to_owned()), "{names:?}");
    assert!(names.contains(&"messaging.message.updated".to_owned()), "{names:?}");
    assert!(names.contains(&"messaging.message.unsent".to_owned()), "{names:?}");
    recorded.assert_broadcasted_where::<MessagingBroadcast>(|sent| {
        sent.name == "messaging.message.sent" && sent.channels == [channel.clone()]
    });
    recorded.assert_broadcasted_where::<ParticipantTyping>(|sent| sent.channels == [channel.clone()]);
    for sent in recorded.broadcasted::<MessagingBroadcast>() {
        testing_for_rust_laravel::json::assert_no_class_names(&sent.payload);
    }
    Ok(())
}

fn public_channel() -> Application {
    common::create_with(&[
        ("REALTIME_MESSAGES", "true"),
        ("MESSAGES_BROADCASTING_THREADS_PUBLIC_CHANNEL", "messaging.public"),
    ])
}

#[laravel::test(app = public_channel)]
async fn a_public_channel_announces_new_threads(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let recorded = broadcast::fake();
    let ada = r(&common::person(Some("Ada")).await?);
    messages()
        .start("Lobby")
        .public()
        .with_participants([ada])
        .create()
        .await?;
    recorded.assert_broadcasted_where::<MessagingBroadcast>(|sent| {
        sent.name == "messaging.thread.created" && sent.channels == ["messaging.public"]
    });
    Ok(())
}

#[laravel::test(app = common::create)]
async fn nothing_broadcasts_when_realtime_is_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let recorded = broadcast::fake();
    let ada = r(&common::person(Some("Ada")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    messages().send(&crew, Some(&ada), "Hello").await?;
    messages().thread(&crew).typing(&ada).await?;
    recorded.assert_nothing_broadcasted();
    Ok(())
}

#[laravel::test(app = realtime)]
async fn only_participants_may_listen(app: Application) -> laravel::Result<()> {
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

    let thread = format!("private-messaging.thread.{}", crew.id);
    app.post("/broadcasting/auth")
        .form(auth(thread.clone()))
        .acting_as(&ada)
        .await
        .assert_ok();
    app.post("/broadcasting/auth")
        .form(auth(thread))
        .acting_as(&eve)
        .await
        .assert_forbidden();
    for bad in [
        "private-messaging.thread.999",
        "private-messaging.thread.05x",
        "private-messaging.thread.x",
    ] {
        app.post("/broadcasting/auth")
            .form(auth(bad.to_owned()))
            .acting_as(&ada)
            .await
            .assert_forbidden();
    }

    let own = format!("private-messaging.participant.contractperson.{}", ada.id);
    app.post("/broadcasting/auth")
        .form(auth(own.clone()))
        .acting_as(&ada)
        .await
        .assert_ok();
    app.post("/broadcasting/auth")
        .form(auth(own))
        .acting_as(&eve)
        .await
        .assert_forbidden();
    app.post("/broadcasting/auth")
        .form(auth(format!("private-messaging.thread.{}", crew.id)))
        .await
        .assert_forbidden();
    Ok(())
}
