//! The PHP twin's contract fixtures: the three tables' schema, and the wire of a fixed scenario
//! (direct keys, channel names, broadcasts, resources, read receipts, unread counts, the
//! notification payload and error messages).

// The PHP scenario is integer-keyed: these run in the default build only.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-ids",
    feature = "ulid-ids"
)))]

mod common;

use std::sync::{LazyLock, Mutex};

use laravel::event::Event;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use messages_for_rust_laravel::resources::{MessageResource, ParticipantResource, ThreadResource};
use messages_for_rust_laravel::{
    Message, MessageType, MessagingBroadcast, NewMessageNotification, Participant, ParticipantRole, ParticipantTyping,
    Thread, messages,
};
use serde_json::{Map, Value, json};

use common::r;

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the PostgreSQL leg checks behaviour only.
    if !common::on_sqlite()? {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(
        common::DIR,
        "contract/schema.sqlite.json",
        &["messaging_threads", "messaging_messages", "messaging_participants"],
    )
    .await
}

static STEP: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("setup".to_owned()));
static BROADCASTS: LazyLock<Mutex<Vec<Value>>> = LazyLock::new(Mutex::default);

fn step() -> String {
    STEP.lock().map_or_default(|step| step.clone())
}

fn record(event: &str, channels: &[String], payload: &Value) {
    if let Ok(mut broadcasts) = BROADCASTS.lock() {
        broadcasts.push(json!({ "step": step(), "event": event, "channels": channels, "payload": payload }));
    }
}

fn create_scenario() -> Application {
    common::configure_with(&[("REALTIME_MESSAGES", "true"), ("MESSAGES_SYSTEM_MESSAGES", "true")])
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: Event<MessagingBroadcast>| {
                if event.channels.is_empty() {
                    return;
                }
                let prefix = if event.public { "" } else { "private-" };
                let channels: Vec<String> = event.channels.iter().map(|name| format!("{prefix}{name}")).collect();
                record(&event.name, &channels, &event.payload);
            });
            events.listen_at_dispatch(async |event: Event<ParticipantTyping>| {
                use laravel::broadcast::Broadcast as _;
                let channels: Vec<String> = event.broadcast_on().map_or_default(|channels| {
                    channels
                        .iter()
                        .map(|channel| format!("private-{}", channel.name()))
                        .collect()
                });
                let payload = event.broadcast_with().unwrap_or_default();
                record(event.broadcast_as(), &channels, &payload);
            });
        })
        .create()
}

fn tick(app: &Application, name: &str) {
    app.travel(1.seconds());
    if let Ok(mut step) = STEP.lock() {
        *step = name.to_owned();
    }
}

async fn error<T>(call: impl Future<Output = Result<T, messages_for_rust_laravel::MessagesError>>) -> String {
    match call.await {
        Ok(_) => "expected the call to fail".to_owned(),
        Err(error) => error.to_string(),
    }
}

async fn fresh_message(id: i64) -> laravel::Result<Message> {
    Message::query()
        .find(id)
        .await?
        .ok_or_else(|| laravel::Error::msg("the message is gone"))
}

#[allow(clippy::too_many_lines)]
#[laravel::test(app = create_scenario)]
async fn the_wire_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let start: Timestamp = "2026-01-02T03:04:05Z"
        .parse()
        .map_err(|error: laravel::time::Error| laravel::Error::msg(error.to_string()))?;
    app.travel_to(start);

    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let cy = r(&common::person(None).await?);
    let acme = r(&common::company().await?);

    tick(&app, "direct");
    let direct = messages().direct(&ada, &bob, None).await?;

    tick(&app, "group");
    let crew = messages()
        .start("Crew")
        .for_context(acme.clone())
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;

    tick(&app, "send");
    let hello = messages()
        .send(
            &crew,
            Some(&ada),
            "Hello crew, this is the first message of our shared thread.",
        )
        .await?;

    tick(&app, "reply");
    let reply = messages()
        .to(&crew)
        .from(bob.clone())
        .replying_to(&hello)
        .send("Hi Ada")
        .await?;

    tick(&app, "direct-send");
    let ping = messages().send(&direct, Some(&bob), "ping").await?;

    tick(&app, "add");
    messages()
        .thread(&crew)
        .participants()
        .add(&cy, None, Some(&ada))
        .await?;

    tick(&app, "read");
    messages().mark_read(&crew, &bob).await?;

    tick(&app, "after-read");
    let late = messages().send(&crew, Some(&ada), "Anyone there?").await?;

    tick(&app, "edit");
    messages()
        .thread(&crew)
        .message(&hello)?
        .edit("Hello crew!", Some(&ada))
        .await?;

    tick(&app, "unsend");
    messages().message(&reply).delete(Some(&bob)).await?;

    tick(&app, "restore");
    let mut restored = fresh_message(reply.id).await?;
    restored.restore().await?;

    tick(&app, "unsend-again");
    messages().message(&restored).delete(Some(&bob)).await?;

    tick(&app, "typing");
    messages().thread(&crew).typing(&ada).await?;

    tick(&app, "rename");
    messages().thread(&crew).rename(Some("Crew HQ"), Some(&ada)).await?;

    tick(&app, "promote");
    messages()
        .thread(&crew)
        .participants()
        .set_role(&bob, ParticipantRole::Admin, Some(&ada))
        .await?;

    tick(&app, "leave");
    messages().thread(&crew).participants().leave(&cy).await?;

    tick(&app, "public");
    let lobby = messages()
        .start("Lobby")
        .public()
        .everyone_can_join()
        .with_participants([cy.clone()])
        .create()
        .await?;

    tick(&app, "read-direct");
    messages().mark_read(&direct, &ada).await?;

    tick(&app, "resources");
    let crew = Thread::query()
        .find(crew.id)
        .await?
        .ok_or_else(|| laravel::Error::msg("crew"))?;
    let direct = Thread::query()
        .find(direct.id)
        .await?
        .ok_or_else(|| laravel::Error::msg("direct"))?;

    let all = Message::query()
        .filter(Message::in_thread(crew.id))
        .order_by(Message::created_at)
        .order_by(Message::id)
        .get()
        .await?;
    let mut rendered = Vec::new();
    for message in &all {
        rendered.push(MessageResource::new(message).with_sender().to_json().await?);
    }

    let mut inbox = Map::new();
    for (name, person) in [("ada", &ada), ("bob", &bob), ("cy", &cy)] {
        let page = messages()
            .inbox_for(person, messages_for_rust_laravel::data::Listing::page(1))
            .await?;
        let mut rows = Vec::new();
        for thread in page.items() {
            rows.push(ThreadResource::inbox(thread, person).to_json().await?);
        }
        inbox.insert(name.to_owned(), Value::Array(rows));
    }

    let mut participants = Vec::new();
    for participant in Participant::query()
        .filter(Participant::in_thread(crew.id))
        .order_by(Participant::id)
        .get()
        .await?
    {
        participants.push(
            ParticipantResource::new(&participant)
                .with_participant()
                .to_json()
                .await?,
        );
    }

    let unread = |person, thread: Option<&Thread>, context: Option<&messages_for_rust_laravel::ModelRef>| {
        let person = std::borrow::ToOwned::to_owned(person);
        let thread = thread.cloned();
        let context = context.cloned();
        async move {
            messages()
                .unread_count(&person, thread.as_ref(), context.as_ref())
                .await
                .map_err(laravel::Error::from)
        }
    };

    let channels = json!({
        "participant": messages().channels().participant(&ada),
        "thread": messages().channels().thread(&crew),
    });

    let hello_fresh = fresh_message(hello.id).await?;
    let late_fresh = fresh_message(late.id).await?;
    let ping_fresh = fresh_message(ping.id).await?;
    let system = all
        .iter()
        .find(|message| message.kind == MessageType::System)
        .cloned()
        .ok_or_else(|| laravel::Error::msg("no notice"))?;

    let broadcasts = BROADCASTS.lock().map_or_default(|broadcasts| broadcasts.clone());

    let wire = json!({
        "direct_keys": {
            "pair": Thread::direct_key_for(&ada, &bob, None)?,
            "pair_reversed": Thread::direct_key_for(&bob, &ada, None)?,
            "self": Thread::direct_key_for(&ada, &ada, None)?,
            "in_context": Thread::direct_key_for(&ada, &bob, Some(&acme))?,
            "stored": direct.direct_key,
        },
        "channels": channels,
        "broadcasts": broadcasts,
        "messages": rendered,
        "inbox": inbox,
        "thread_with_context": ThreadResource::new(&crew).with_context().to_json().await?,
        "thread_bare": ThreadResource::new(&Thread::query().find(lobby.id).await?.ok_or_else(|| laravel::Error::msg("lobby"))?).to_json().await?,
        "participants": participants,
        "unread": {
            "ada": {
                "crew": unread(&ada, Some(&crew), None).await?,
                "direct": unread(&ada, Some(&direct), None).await?,
                "all": unread(&ada, None, None).await?,
                "acme": unread(&ada, None, Some(&acme)).await?,
            },
            "bob": {
                "crew": unread(&bob, Some(&crew), None).await?,
                "direct": unread(&bob, Some(&direct), None).await?,
                "all": unread(&bob, None, None).await?,
                "acme": unread(&bob, None, Some(&acme)).await?,
            },
            "cy": {
                "crew": unread(&cy, Some(&crew), None).await?,
                "all": unread(&cy, None, None).await?,
            },
        },
        "read_receipts": {
            "hello_seen_by": crew.seen_by(&hello_fresh).await?.iter().map(|participant| participant.id).collect::<Vec<_>>(),
            "late_seen_by": crew.seen_by(&late_fresh).await?.iter().map(|participant| participant.id).collect::<Vec<_>>(),
            "ping_read_by_ada": ping_fresh.is_read_by(&ada).await?,
            "ping_read_by_bob": ping_fresh.is_read_by(&bob).await?,
            "late_read_by_bob": late_fresh.is_read_by(&bob).await?,
        },
        "previews": {
            "latest_crew": crew.latest_message_preview().await?,
            "latest_direct": direct.latest_message_preview().await?,
            "unsent": fresh_message(reply.id).await?.preview(),
        },
        "notification": NewMessageNotification::new(late.clone()).payload(),
        "notification_system": NewMessageNotification::new(system).payload(),
        "errors": {
            "send_after_leaving": error(messages().send(&crew, Some(&cy), "still here?")).await,
            "reply_across_threads": error(messages().to(&direct).from(ada.clone()).replying_to(&hello).send("wrong thread")).await,
            "direct_is_closed": error(messages().thread(&direct).participants().add(&cy, None, None)).await,
            "ownership_by_transfer": error(messages().thread(&crew).participants().set_role(&bob, ParticipantRole::Owner, Some(&ada))).await,
            "owner_must_transfer": error(messages().thread(&crew).participants().leave(&ada)).await,
            "requires_role": error(messages().thread(&crew).participants().set_role(&bob, ParticipantRole::Member, Some(&bob))).await,
            "not_a_participant": error(messages().mark_read(&direct, &cy)).await,
            "not_the_owner": error(messages().thread(&crew).participants().transfer_ownership(&bob, &ada)).await,
            "direct_has_no_roles": error(messages().thread(&direct).participants().set_role(&bob, ParticipantRole::Admin, None)).await,
            "already_deleted": error(messages().message(&fresh_message(reply.id).await?).edit("again", None)).await,
            "edit_by_other": error(messages().message(&hello_fresh).edit("mine now", Some(&bob))).await,
            "message_in_another_thread": messages().thread(&direct).message(&hello).err().map(|error| error.to_string()),
            "join_closed_thread": error(messages().thread(&crew).participants().add(&cy, None, Some(&cy))).await,
        },
    });

    tick(&app, "prune");
    app.travel(100.days());
    let pruned = messages().prune(Some(90), Some(&crew)).await?;
    let crew_after = Thread::query()
        .find(crew.id)
        .await?
        .ok_or_else(|| laravel::Error::msg("crew"))?;
    let mut wire = wire;
    wire["pruned"] = json!(pruned);
    wire["after_prune"] = json!({
        "crew_latest": crew_after.last_message_id,
        "crew_remaining": Message::query().filter(Message::in_thread(crew.id)).count().await?,
        "unread_bob_crew": unread(&bob, Some(&crew_after), None).await?,
    });

    // The template variants run in their own applications below.
    let mut golden = testing_for_rust_laravel::goldens::json(common::DIR, "contract/wire.json");
    if let Some(channels) = golden["channels"].as_object_mut() {
        for key in ["alias", "alias_unsafe", "type", "name"] {
            channels.remove(key);
        }
    }
    if golden != wire {
        let expected = serde_json::to_string_pretty(&golden).unwrap_or_default();
        let actual = serde_json::to_string_pretty(&wire).unwrap_or_default();
        panic!("output differs from golden contract/wire.json\n--- golden\n{expected}\n--- actual\n{actual}");
    }
    Ok(())
}

fn with_template(template: &'static str) -> Application {
    common::create_with(&[("MESSAGES_BROADCASTING_THREADS_PER_PARTICIPANT_CHANNEL", template)])
}

fn golden_channel(key: &str) -> Value {
    testing_for_rust_laravel::goldens::json(common::DIR, "contract/wire.json")["channels"][key].clone()
}

fn channel_of(kind: &str) -> Value {
    json!(
        messages()
            .channels()
            .participant(&messages_for_rust_laravel::ModelRef::new(kind, 7))
    )
}

fn with_alias() -> Application {
    with_template("messaging.participant.{alias}.{id}")
}

// The channel names need the application's config, which the test macro sets up.
#[allow(clippy::unused_async)]
#[laravel::test(app = with_alias)]
async fn the_alias_channel_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert_eq!(channel_of("ContractPerson"), golden_channel("alias"));
    assert_eq!(channel_of("App\\Models\\User"), golden_channel("alias_unsafe"));
    Ok(())
}

fn with_type() -> Application {
    with_template("messaging.participant.{type}.{id}")
}

#[allow(clippy::unused_async)]
#[laravel::test(app = with_type)]
async fn the_type_channel_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert_eq!(channel_of("ContractPerson"), golden_channel("type"));
    Ok(())
}

fn with_name() -> Application {
    with_template("messaging.participant.{name}.{id}")
}

#[allow(clippy::unused_async)]
#[laravel::test(app = with_name)]
async fn the_name_channel_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert_eq!(channel_of("team_member"), golden_channel("name"));
    Ok(())
}
