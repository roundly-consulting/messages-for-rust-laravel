//! UUID and ULID keys: senders, participants and contexts with the `uuid-keys` / `ulid-keys`
//! features (`MESSAGES_KEY_TYPE`), and the package's own rows with `uuid-ids` / `ulid-ids`
//! (`MESSAGES_PRIMARY_KEY_TYPE`). Rows store the keys as PHP does, a key of another type or
//! spelling is refused, and the key-type settings must name the built types.

#![cfg(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-ids",
    feature = "ulid-ids"
))]
// Each test needs one axis; the imports serve whichever runs.
#![allow(unused_imports)]

mod common;

use laravel::testing::prelude::*;
use laravel::time::ToSpan as _;
use messages_for_rust_laravel::{
    Message, MessagesError, ModelRef, Participant, Thread, host_key_type, messages, primary_key_type, register_channels,
};
use serde_json::json;

use common::r;

/// The other case of a key: a UUID upper-cased, a ULID lower-cased (neither is what PHP stores).
fn respelled(key: &str) -> String {
    if key.chars().any(|c| c.is_ascii_lowercase()) {
        key.to_uppercase()
    } else {
        key.to_lowercase()
    }
}

/// A key with its first half upper case and the rest lower case.
fn mixed(key: &str) -> String {
    let (head, tail) = key.split_at(key.len() / 2);
    let mixed = format!("{}{}", head.to_uppercase(), tail.to_lowercase());
    assert!(
        mixed != key.to_lowercase() && mixed != key.to_uppercase(),
        "{mixed} is one case"
    );
    mixed
}

async fn boot_error(envs: &[(&str, &str)]) -> String {
    common::configure_with(envs)
        .create()
        .boot()
        .await
        .err()
        .map_or_else(String::new, |error| error.to_string())
}

/// A column of the first row of `table`, read as text.
async fn stored(table: &str, column: &str) -> laravel::Result<Option<String>> {
    laravel::db::table(table)
        .value::<String>(laravel::db::col(column))
        .await
}

#[cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]
#[laravel::test(app = common::create)]
async fn string_keyed_hosts_are_stored_by_their_keys(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::person(Some("Ada")).await?;
    let bob = common::person(Some("Bob")).await?;
    let company = common::company().await?;
    let thread = messages().direct(&r(&ada), &r(&bob), Some(&r(&company))).await?;
    assert_eq!(thread.context_id, Some(company.id));
    assert_eq!(thread.context(), Some(r(&company)));
    let sent = messages().send(&thread, Some(&r(&ada)), "Hello").await?;
    assert_eq!(sent.sender_id, Some(ada.id));
    // The columns hold the keys as PHP writes them: UUIDs and ULIDs lower case.
    assert_eq!(
        stored("messaging_messages", "sender_id").await?,
        Some(ada.id.to_string())
    );
    assert_eq!(
        stored("messaging_threads", "context_id").await?,
        Some(company.id.to_string())
    );
    let mut keys: Vec<_> = thread
        .participants()
        .await?
        .into_iter()
        .map(|participant: Participant| participant.participant_id)
        .collect();
    keys.sort();
    let mut expected = vec![ada.id, bob.id];
    expected.sort();
    assert_eq!(keys, expected);
    assert_eq!(messages().unread_count(&r(&bob), Some(&thread), None).await?, 1);
    assert_eq!(messages().unread_count(&r(&bob), None, Some(&r(&company))).await?, 1);
    messages().mark_read(&thread, &r(&bob)).await?;
    assert_eq!(messages().unread_count(&r(&bob), None, None).await?, 0);
    Ok(())
}

#[cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]
#[laravel::test(app = common::create)]
async fn a_key_of_another_type_or_spelling_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::person(Some("Ada")).await?;
    let bob = common::person(Some("Bob")).await?;
    let thread = messages().direct(&r(&ada), &r(&bob), None).await?;
    let described = if host_key_type() == "uuid" { "UUID" } else { "ULID" };
    for sender in [
        ModelRef::new(r(&ada).kind, 5),
        ModelRef::new(r(&ada).kind, "5"),
        ModelRef::new(r(&ada).kind, respelled(&ada.id.to_string())),
        // Laravel Rust 0.4's `Ulid` / `Uuid` parse mixed case; the canonical spelling check refuses it.
        ModelRef::new(r(&ada).kind, mixed(&ada.id.to_string())),
        ModelRef::new(r(&ada).kind, format!(" {}", ada.id)),
    ] {
        let refused = messages().send(&thread, Some(&sender), "it is me").await;
        let Err(MessagesError::UnsupportedKey(given)) = &refused else {
            panic!("{sender:?}: {refused:?}");
        };
        assert_eq!(given, &sender);
        let message = refused.err().map_or_else(String::new, |error| error.to_string());
        assert!(
            message.starts_with(&format!("Only {described} model keys")),
            "{message}"
        );
    }
    let refused = messages()
        .start("Crew")
        .with_participants([r(&ada), ModelRef::new(r(&bob).kind, 7)])
        .create()
        .await;
    assert!(matches!(refused, Err(MessagesError::UnsupportedKey(_))), "{refused:?}");
    let refused = messages()
        .direct(&r(&ada), &r(&bob), Some(&ModelRef::new("Company", "not-a-key")))
        .await;
    assert!(matches!(refused, Err(MessagesError::UnsupportedKey(_))), "{refused:?}");
    assert_eq!(Message::query().count().await?, 0, "nothing was written");
    Ok(())
}

#[cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]
#[laravel::test]
async fn the_key_type_setting_must_name_the_built_type() {
    let error = boot_error(&[("MESSAGES_KEY_TYPE", "bigint")]).await;
    assert!(error.contains("`messages.key_type`"), "{error}");
    assert!(error.contains(&format!("expected {}", host_key_type())), "{error}");
    assert!(error.contains("feature off for bigint"), "{error}");
    let error = boot_error(&[("MESSAGES_KEY_TYPE", "uiid")]).await;
    assert!(error.contains("`messages.key_type`"), "{error}");
    // Any case and surrounding blanks name the same type (PHP `KeyType::fromConfig`).
    let spelled = format!("  {}  ", host_key_type().to_uppercase());
    assert_eq!(boot_error(&[("MESSAGES_KEY_TYPE", &spelled)]).await, "", "{spelled:?}");
}

#[cfg(any(feature = "uuid-ids", feature = "ulid-ids"))]
#[laravel::test(app = common::create)]
async fn package_rows_are_keyed_by_the_built_type(app: Application) -> laravel::Result<()> {
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let thread = messages()
        .start("Crew")
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    let id = thread.id.to_string();
    assert_eq!(primary_key_type(), if id.contains('-') { "uuid" } else { "ulid" });
    assert_eq!(stored("messaging_threads", "id").await?, Some(id.clone()));

    let hello = messages().send(&thread, Some(&ada), "Hello").await?;
    let reply = messages()
        .to(&thread)
        .from(bob.clone())
        .replying_to(&hello)
        .send("Hi")
        .await?;
    assert_eq!(reply.thread_id, thread.id);
    assert_eq!(reply.parent_message_id, Some(hello.id));
    let latest = Thread::query()
        .find(thread.id)
        .await?
        .and_then(|found| found.last_message_id);
    assert_eq!(latest, Some(reply.id));
    let participation = messages().mark_read(&thread, &ada).await?;
    assert_eq!(participation.thread_id, thread.id);
    assert_eq!(participation.last_read_message_id, Some(reply.id));
    assert_eq!(messages().unread_count(&ada, Some(&thread), None).await?, 0);
    assert_eq!(messages().unread_count(&bob, Some(&thread), None).await?, 1);

    // The prune command takes the canonical spelling only.
    app.travel(100.days());
    for other in [respelled(&id), "1".to_owned()] {
        app.command(&format!("messages:prune --thread={other}"))
            .await
            .assert_failed()
            .assert_error_output_contains(&format!("No thread with id [{other}] exists."));
    }
    app.command(&format!("messages:prune --thread={id}"))
        .await
        .assert_successful()
        .assert_output_contains("Pruned 2 message(s) older than 90 day(s).");
    assert_eq!(Message::query().count().await?, 0);
    Ok(())
}

#[cfg(any(feature = "uuid-ids", feature = "ulid-ids"))]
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

#[cfg(any(feature = "uuid-ids", feature = "ulid-ids"))]
#[laravel::test(app = realtime)]
async fn thread_channels_name_the_canonical_key(app: Application) -> laravel::Result<()> {
    let _recorded = laravel::broadcast::fake();
    let ada_model = common::person(Some("Ada")).await?;
    let ada = common::login(&ada_model).await?;
    let crew = messages()
        .start("Crew")
        .with_participants([r(&ada_model)])
        .create()
        .await?;
    let auth = |channel: String| json!({ "socket_id": "1234.5678", "channel_name": channel });
    let id = crew.id.to_string();
    app.post("/broadcasting/auth")
        .form(auth(format!("private-messaging.thread.{id}")))
        .acting_as(&ada)
        .await
        .assert_ok();
    for other in [respelled(&id), "1".to_owned()] {
        app.post("/broadcasting/auth")
            .form(auth(format!("private-messaging.thread.{other}")))
            .acting_as(&ada)
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[cfg(any(feature = "uuid-ids", feature = "ulid-ids"))]
#[laravel::test]
async fn the_primary_key_type_setting_must_name_the_built_type() {
    let error = boot_error(&[("MESSAGES_PRIMARY_KEY_TYPE", "bigint")]).await;
    assert!(error.contains("`messages.primary_key_type`"), "{error}");
    assert!(error.contains("`uuid-ids` / `ulid-ids` feature off"), "{error}");
    // The other string type names its feature.
    let other = if primary_key_type() == "uuid" { "ulid" } else { "uuid" };
    let error = boot_error(&[("MESSAGES_PRIMARY_KEY_TYPE", other)]).await;
    assert!(error.contains(&format!("enable the `{other}-ids` feature")), "{error}");
    let spelled = format!(" {} ", primary_key_type().to_uppercase());
    assert_eq!(
        boot_error(&[("MESSAGES_PRIMARY_KEY_TYPE", &spelled)]).await,
        "",
        "{spelled:?}"
    );
}

/// Q28: ULID message keys bind lower case, as PHP's `HasUlids` stores them, so the prune's keyset
/// walk over rows PHP wrote moves past every page.
#[cfg(feature = "ulid-ids")]
#[laravel::test(app = common::create)]
async fn pruning_lower_case_ulids_walks_every_page(app: Application) -> laravel::Result<()> {
    let ada = r(&common::person(Some("Ada")).await?);
    let thread = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    for body in ["one", "two"] {
        let sent = messages().send(&thread, Some(&ada), body).await?;
        laravel::db::table("messaging_messages")
            .filter(laravel::db::col("id").eq(sent.id))
            .update(laravel::db::values! { id: sent.id.to_string().to_ascii_lowercase() })
            .await?;
    }
    let ids: Vec<String> = laravel::db::table("messaging_messages")
        .select(["id"])
        .pluck("id")
        .await?;
    assert!(ids.iter().all(|id| *id == id.to_lowercase()), "{ids:?}");
    app.travel(100.days());
    let pruned = tokio::time::timeout(std::time::Duration::from_secs(30), messages().prune(Some(90), None)).await;
    let Ok(pruned) = pruned else {
        panic!("it repeated a page forever");
    };
    // The thread's opening system message is older too.
    assert!(pruned? >= 2);
    assert_eq!(Message::query().count().await?, 0);
    Ok(())
}

/// Q28: ULID host keys are stored lower case, as PHP's `HasUlids` writes them.
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = common::create)]
async fn ulid_host_keys_are_stored_lower_case(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::person(Some("Ada")).await?;
    let bob = common::person(Some("Bob")).await?;
    let thread = messages().direct(&r(&ada), &r(&bob), None).await?;
    messages().send(&thread, Some(&r(&ada)), "Hello").await?;
    let sender = stored("messaging_messages", "sender_id").await?.unwrap_or_default();
    assert_eq!(sender, sender.to_lowercase());
    assert_eq!(sender, ada.id.to_string().to_lowercase());
    Ok(())
}
