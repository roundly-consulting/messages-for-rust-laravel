//! Threads and messages: direct threads, listings, unread counts, read receipts, replies, edits,
//! unsends, the latest-message pointer and pruning (the PHP `DirectThreadsTest`, `InboxTest`,
//! `ReadReceiptsTest`, `RepliesTest`, `LatestMessagePointerTest`, `PruneMessagesCommandTest`).

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use messages_for_rust_laravel::data::{Listing, NewThread};
use messages_for_rust_laravel::{
    Message, MessageDeleted, MessageEdited, MessageSent, MessagesError, ModelRef, Participant, Thread, ThreadCreated,
    ThreadRead, messages,
};

use common::r;

async fn pair() -> laravel::Result<(ModelRef, ModelRef)> {
    Ok((
        r(&common::person(Some("Ada")).await?),
        r(&common::person(Some("Bob")).await?),
    ))
}

async fn crew(ada: &ModelRef, bob: &ModelRef) -> Result<Thread, MessagesError> {
    messages()
        .start("Crew")
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await
}

async fn fresh(thread: &Thread) -> laravel::Result<Thread> {
    Thread::query()
        .find(thread.id)
        .await?
        .ok_or_else(|| laravel::Error::msg("the thread is gone"))
}

#[laravel::test(app = common::create)]
async fn a_pair_shares_one_direct_thread(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = pair().await?;
    let events = event::fake();
    let first = messages().direct(&ada, &bob, None).await?;
    let second = messages().direct(&bob, &ada, None).await?;
    assert_eq!(first.id, second.id);
    assert!(first.is_direct);
    events.assert_dispatched_times::<ThreadCreated>(1);

    let company = r(&common::company().await?);
    let scoped = messages().direct(&ada, &bob, Some(&company)).await?;
    assert_ne!(scoped.id, first.id);
    assert_eq!(scoped.context(), Some(company));

    let note = messages().direct(&ada, &ada, None).await?;
    assert_eq!(note.participants().await?.len(), 1);

    let three = messages()
        .start_unnamed()
        .direct()
        .with_participants([ada.clone(), bob.clone(), r(&common::person(None).await?)])
        .create()
        .await;
    assert!(matches!(three, Err(MessagesError::DirectThreadTakesTwo)), "{three:?}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_direct_thread_whose_participant_left_is_replaced(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = pair().await?;
    let first = messages().direct(&ada, &bob, None).await?;
    messages().thread(&first).participants().leave(&bob).await?;
    let second = messages().direct(&ada, &bob, None).await?;
    assert_ne!(first.id, second.id);
    assert_eq!(fresh(&first).await?.direct_key, None);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn sending_counts_unread_until_read(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = pair().await?;
    let thread = crew(&ada, &bob).await?;
    let events = event::fake().only::<MessageSent>().only::<ThreadRead>();

    let first = messages().send(&thread, Some(&ada), "one").await?;
    let second = messages().send(&thread, Some(&ada), "two").await?;
    events.assert_dispatched_times::<MessageSent>(2);
    assert_eq!(messages().unread_count(&bob, Some(&thread), None).await?, 2);
    assert_eq!(messages().unread_count(&ada, Some(&thread), None).await?, 0);
    assert!(!first.is_read_by(&bob).await?);

    let participation: Participant = messages().mark_read(&thread, &bob).await?;
    assert!(participation.read_at.is_some());
    assert!(!participation.has_unread().await?);
    events.assert_dispatched::<ThreadRead>();
    assert_eq!(messages().unread_count(&bob, None, None).await?, 0);
    assert!(first.is_read_by(&bob).await?);
    assert_eq!(thread.seen_by(&first).await?.len(), 1);

    let latest = fresh(&thread).await?.latest_message().await?.map(|message| message.id);
    assert_eq!(latest, Some(second.id));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn replies_quote_their_parent_in_the_same_thread(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = pair().await?;
    let thread = crew(&ada, &bob).await?;
    let other = messages().direct(&ada, &bob, None).await?;
    let hello = messages().send(&thread, Some(&ada), "Hello").await?;

    let reply = messages()
        .to(&thread)
        .from(bob.clone())
        .replying_to(&hello)
        .send("Hi")
        .await?;
    assert_eq!(reply.parent_message_id, Some(hello.id));
    assert_eq!(
        reply
            .meta_value("quote")
            .and_then(|quote| quote.get("excerpt").cloned()),
        Some("Hello".into())
    );

    let across = messages()
        .to(&other)
        .from(bob.clone())
        .replying_to(&hello)
        .send("x")
        .await;
    assert!(matches!(across, Err(MessagesError::ReplyAcrossThreads)), "{across:?}");
    let handle = messages().thread(&other).message(&hello);
    assert!(matches!(handle, Err(MessagesError::MessageInAnotherThread(_))));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn edits_stamp_the_message_and_unsends_hide_it(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = pair().await?;
    let thread = crew(&ada, &bob).await?;
    let events = event::fake().only::<MessageEdited>().only::<MessageDeleted>();
    let hello = messages().send(&thread, Some(&ada), "Hello").await?;

    let edited = messages().message(&hello).edit("Hello!", Some(&ada)).await?;
    assert_eq!(edited.message, "Hello!");
    assert!(edited.meta_value("edited_at").is_some());
    events.assert_dispatched::<MessageEdited>();

    let unsent = messages().message(&edited).delete(Some(&ada)).await?;
    assert!(unsent.trashed());
    events.assert_dispatched::<MessageDeleted>();
    let listed = messages().thread(&thread).messages(Listing::default()).await?;
    assert!(listed.items().is_empty());
    assert_eq!(fresh(&thread).await?.last_message_id, None);
    assert_eq!(messages().unread_count(&bob, Some(&thread), None).await?, 0);

    let mut restored = unsent.clone();
    restored.restore().await?;
    assert_eq!(fresh(&thread).await?.last_message_id, Some(hello.id));
    assert_eq!(
        messages()
            .thread(&thread)
            .messages(Listing::default())
            .await?
            .items()
            .len(),
        1
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn inboxes_list_the_participants_threads_newest_first(app: Application) -> laravel::Result<()> {
    let (ada, bob) = pair().await?;
    let company = r(&common::company().await?);
    let older = crew(&ada, &bob).await?;
    app.travel(1.minutes());
    let newer = messages()
        .start("Work")
        .for_context(company.clone())
        .with_participants([ada.clone()])
        .create()
        .await?;
    let lobby = messages()
        .start("Lobby")
        .public()
        .with_participants([bob.clone()])
        .create()
        .await?;

    let inbox = messages().inbox_for(&ada, Listing::default()).await?;
    let ids: Vec<messages_for_rust_laravel::MessagingId> = inbox.items().iter().map(|thread| thread.id).collect();
    assert_eq!(ids, vec![newer.id, older.id]);

    let paged = messages()
        .inbox_for(&ada, Listing::page(2).per_page(1).page_name("p"))
        .await?;
    assert_eq!(
        paged.items().iter().map(|thread| thread.id).collect::<Vec<_>>(),
        vec![older.id]
    );

    let scoped = messages()
        .inbox_for(&ada, Listing::default().in_context(company.clone()))
        .await?;
    assert_eq!(scoped.items().len(), 1);

    let visible = messages().threads(Some(&ada), Listing::default()).await?;
    assert!(visible.items().iter().any(|thread| thread.id == lobby.id));
    let anonymous = messages().threads(None, Listing::default()).await?;
    assert_eq!(
        anonymous.items().iter().map(|thread| thread.id).collect::<Vec<_>>(),
        vec![lobby.id]
    );

    let all = messages_for_rust_laravel::api().await?.threads_of(&ada, None).await?;
    assert_eq!(all.len(), 2);
    let in_company = messages_for_rust_laravel::api()
        .await?
        .threads_of(&ada, Some(&company))
        .await?;
    assert_eq!(in_company.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn unread_counts_follow_context(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = pair().await?;
    let company = r(&common::company().await?);
    let plain = crew(&ada, &bob).await?;
    let work = messages()
        .start("Work")
        .for_context(company.clone())
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    messages().send(&plain, Some(&ada), "a").await?;
    messages().send(&work, Some(&ada), "b").await?;
    messages().send(&work, Some(&ada), "c").await?;

    assert_eq!(messages().unread_count(&bob, None, None).await?, 3);
    assert_eq!(messages().unread_count(&bob, None, Some(&company)).await?, 2);
    assert_eq!(messages().unread_count(&bob, Some(&work), None).await?, 2);
    assert!(work.is_in_context(Some(&company)));
    assert_eq!(work.unread_count_for(&bob).await?, 2);

    // A trashed thread counts for nothing.
    let mut trashed = fresh(&work).await?;
    trashed.trash().await?;
    assert_eq!(messages().unread_count(&bob, None, None).await?, 1);
    trashed.restore().await?;
    assert_eq!(messages().unread_count(&bob, None, None).await?, 3);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn pruning_removes_old_messages_and_moves_the_pointer(app: Application) -> laravel::Result<()> {
    let (ada, bob) = pair().await?;
    let thread = crew(&ada, &bob).await?;
    let other = messages().direct(&ada, &bob, None).await?;
    messages().send(&thread, Some(&ada), "old").await?;
    messages().send(&other, Some(&ada), "old too").await?;
    app.travel(40.days());
    let recent = messages().send(&thread, Some(&ada), "recent").await?;

    let invalid = messages().prune(Some(0), None).await;
    assert!(
        matches!(invalid, Err(MessagesError::InvalidPruneWindow(0))),
        "{invalid:?}"
    );

    assert_eq!(messages().prune(Some(30), Some(&thread)).await?, 1);
    assert_eq!(fresh(&thread).await?.last_message_id, Some(recent.id));
    assert_eq!(messages().prune(Some(30), None).await?, 1);
    assert_eq!(messages().prune(Some(30), None).await?, 0);
    assert_eq!(Message::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_prune_command_validates_and_reports(app: Application) -> laravel::Result<()> {
    let (ada, bob) = pair().await?;
    let thread = crew(&ada, &bob).await?;
    messages().send(&thread, Some(&ada), "old").await?;
    app.travel(100.days());

    for bad in ["0", "05", "x", "-1"] {
        app.command(&format!("messages:prune --days={bad}"))
            .await
            .assert_failed()
            .assert_error_output_contains(&format!(
                "The --days option must be a whole number of at least 1, [{bad}] given."
            ));
    }
    app.command("messages:prune --thread=999")
        .await
        .assert_failed()
        .assert_error_output_contains("No thread with id [999] exists.");
    app.command(&format!("messages:prune --thread={}", thread.id))
        .await
        .assert_successful()
        .assert_output_contains("Pruned 1 message(s) older than 90 day(s).");
    app.command("messages:prune --days=5")
        .await
        .assert_successful()
        .assert_output_contains("Pruned 0 message(s) older than 5 day(s).");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_data_builders_start_threads_too(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = pair().await?;
    let api = messages_for_rust_laravel::api().await?;
    let named = api
        .start(NewThread::named("Plans").with_participants([ada.clone(), bob.clone()]))
        .await?;
    assert_eq!(named.name.as_deref(), Some("Plans"));
    let direct = api.start(NewThread::direct(ada.clone(), bob.clone())).await?;
    assert!(direct.is_direct);
    assert_eq!(api.role_of(&named, &ada).await?, named.role_of(&ada).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_held_thread_reads_its_latest_message_from_the_database(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    messages().send(&crew, Some(&ada), "One").await?;
    let last = messages().send(&crew, Some(&ada), "Two").await?;
    let latest = crew.latest_message().await?.expect("the latest message");
    assert_eq!(latest.id, last.id);
    assert_eq!(crew.latest_message_preview().await?.as_deref(), Some("Two"));
    Ok(())
}
