//! The fake: it forwards every call to the real manager, records the writes, and asserts on them
//! (the PHP `MessagesFakeTest`).

mod common;

use laravel::testing::prelude::*;
use messages_for_rust_laravel::data::Listing;
use messages_for_rust_laravel::{HasMessaging, MessagingOperation, ModelRef, ParticipantRole, messages};

use common::r;

#[laravel::test(app = common::create)]
async fn the_fake_records_every_write(app: Application) -> laravel::Result<()> {
    let fake = common::faked(&app);
    fake.assert_nothing_created();
    fake.assert_nothing_sent();
    fake.assert_nothing_renamed();
    fake.assert_nothing_archived();
    fake.assert_nothing_marked_read();
    fake.assert_nothing_typing();
    fake.assert_nothing_added();
    fake.assert_nothing_removed();
    fake.assert_nothing_role_changed();
    fake.assert_nothing_transferred();
    fake.assert_nothing_edited();
    fake.assert_nothing_deleted();
    fake.assert_nothing_pruned();

    let ada_model = common::person(Some("Ada")).await?;
    let ada = r(&ada_model);
    let bob = r(&common::person(Some("Bob")).await?);
    let cy = r(&common::person(Some("Cy")).await?);
    let acme = r(&common::company().await?);

    let crew = messages()
        .start("Crew")
        .for_context(acme.clone())
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    fake.assert_thread_created(Some("Crew"), Some(&acme));
    fake.assert_thread_created(None, None);

    let direct = messages().direct(&ada, &bob, None).await?;
    messages().direct(&bob, &ada, None).await?;
    assert_eq!(fake.recorded(Some(MessagingOperation::Direct)).len(), 2);
    let _ = direct;

    let hello = messages().send(&crew, Some(&ada), "Hello").await?;
    ada_model.send_message_to(&crew, "Again").await?;
    fake.assert_sent(Some("Hello"), Some(&crew));
    fake.assert_sent(None, None);
    fake.assert_sent_count(2);

    messages().thread(&crew).rename(Some("Crew HQ"), Some(&ada)).await?;
    fake.assert_thread_renamed(&crew, Some("Crew HQ"));
    messages().mark_read(&crew, &bob).await?;
    fake.assert_marked_read(&crew, Some(&bob));
    fake.assert_marked_read(&crew, None);
    messages().thread(&crew).typing(&ada).await?;
    fake.assert_typing(&crew, Some(&ada));

    let participants = messages().thread(&crew).participants();
    participants.add(&cy, None, Some(&ada)).await?;
    participants.add(&cy, None, Some(&ada)).await?;
    fake.assert_participant_added(&crew, Some(&cy));
    assert_eq!(fake.recorded(Some(MessagingOperation::AddParticipant)).len(), 2);
    participants.set_role(&bob, ParticipantRole::Admin, Some(&ada)).await?;
    fake.assert_role_changed(&crew, Some(&bob), Some(ParticipantRole::Admin));
    participants.remove(&cy, Some(&ada)).await?;
    fake.assert_participant_removed(&crew, Some(&cy));
    participants.transfer_ownership(&ada, &bob).await?;
    fake.assert_ownership_transferred(&crew, Some(&bob));

    let edited = messages().message(&hello).edit("Hello!", Some(&ada)).await?;
    fake.assert_edited(&hello, Some("Hello!"));
    messages().message(&edited).delete(Some(&ada)).await?;
    fake.assert_deleted(&hello);

    messages().thread(&crew).archive(Some(&bob)).await?;
    fake.assert_thread_archived(&crew);
    messages().prune(Some(30), None).await?;
    fake.assert_pruned(Some(30));
    fake.assert_pruned(None);

    // Reads go through without being recorded.
    let before = fake.recorded(None).len();
    messages().inbox_for(&ada, Listing::default()).await?;
    messages().unread_count(&ada, None, None).await?;
    messages().thread(&crew).messages(Listing::default()).await?;
    messages().current_context().await?;
    assert_eq!(fake.recorded(None).len(), before);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_refused_call_is_not_recorded(app: Application) -> laravel::Result<()> {
    let fake = common::faked(&app);
    let ada = r(&common::person(Some("Ada")).await?);
    let eve = r(&common::person(Some("Eve")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    assert!(messages().send(&crew, Some(&eve), "let me in").await.is_err());
    fake.assert_nothing_sent();
    Ok(())
}

fn missing(fake: impl FnOnce(&messages_for_rust_laravel::MessagesFake)) {
    fake(&messages_for_rust_laravel::MessagesFake::new());
}

#[test]
#[should_panic(expected = "Expected a thread named [Crew] to be created, but none was.")]
fn a_missing_thread_fails() {
    missing(|fake| fake.assert_thread_created(Some("Crew"), None));
}

#[test]
#[should_panic(expected = "Expected a message with body [Hello] to be sent.")]
fn a_missing_send_fails() {
    missing(|fake| fake.assert_sent(Some("Hello"), None));
}

#[test]
#[should_panic(expected = "Expected 1 message(s) to be sent, but 0 were.")]
fn a_wrong_send_count_fails() {
    missing(|fake| fake.assert_sent_count(1));
}

#[test]
#[should_panic(expected = "Expected messages older than 5 day(s) to be pruned.")]
fn a_missing_prune_fails() {
    missing(|fake| fake.assert_pruned(Some(5)));
}

#[laravel::test(app = common::create)]
async fn the_nothing_assertions_fail_after_a_call(app: Application) -> laravel::Result<()> {
    let fake = common::faked(&app);
    let ada = r(&common::person(Some("Ada")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    messages().send(&crew, Some(&ada), "x").await?;
    let created = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fake.assert_nothing_created()));
    assert!(created.is_err());
    let sent = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fake.assert_nothing_sent()));
    assert!(sent.is_err());
    let other: ModelRef = r(&common::person(Some("Bob")).await?);
    let typing = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fake.assert_typing(&crew, Some(&other))));
    assert!(typing.is_err());
    Ok(())
}
