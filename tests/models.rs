//! The models: factories, query conditions, soft deletes and the participation helpers (the PHP
//! `ThreadTest`, `MessageTest`, `ParticipantTest`, `ScopesTest` and `ThreadMethodsTest`).

mod common;

use laravel::model::Model;
use laravel::testing::prelude::*;
use messages_for_rust_laravel::{Message, MessageType, ModelRef, Participant, ParticipantRole, Thread, messages};

use common::r;

#[laravel::test(app = common::create)]
async fn the_factories_build_each_shape(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);

    let group = Thread::factory().create().await?;
    assert!(!group.is_public && !group.is_direct && group.name.is_some());
    let public = Thread::factory().public().create().await?;
    assert!(public.is_public);
    let open = Thread::factory().open().create().await?;
    assert!(open.everyone_can_join);
    let private = Thread::factory().public().private().create().await?;
    assert!(!private.is_public);
    let direct = Thread::factory().direct().create().await?;
    assert!(direct.is_direct && direct.name.is_none());

    let owner = Participant::factory()
        .in_thread(&group)
        .of(&ada)
        .owner()
        .unread()
        .create()
        .await?;
    assert_eq!(owner.role, Some(ParticipantRole::Owner));
    assert_eq!(owner.participant(), ada);
    let admin = Participant::factory().role(ParticipantRole::Admin).create().await?;
    assert_eq!(admin.participant_type, "user");
    assert!(admin.find_thread().await?.is_some());

    let text = Message::factory().in_thread(&group).from(&ada).create().await?;
    assert_eq!(text.sender(), Some(ada.clone()));
    let notice = Message::factory().in_thread(&group).system().create().await?;
    assert_eq!(notice.kind, MessageType::System);
    assert_eq!(notice.sender(), None);
    assert_eq!(text.find_thread().await?.map(|thread| thread.id), Some(group.id));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_conditions_select_threads(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let acme = r(&common::company().await?);
    let crew = messages()
        .start("Crew")
        .for_context(acme.clone())
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    let direct = messages().direct(&ada, &bob, None).await?;
    let lobby = messages()
        .start("Lobby")
        .public()
        .with_participants([bob.clone()])
        .create()
        .await?;

    let ids = |threads: Vec<Thread>| threads.into_iter().map(|thread| thread.id).collect::<Vec<_>>();
    let by_id = || Thread::query().order_by(Thread::id);
    assert_eq!(ids(by_id().filter(Thread::direct()).get().await?), vec![direct.id]);
    assert_eq!(
        ids(by_id().filter(Thread::with_participant(&ada)?).get().await?),
        vec![crew.id, direct.id]
    );
    assert_eq!(
        ids(by_id().filter(Thread::visible_to(Some(&ada))?).get().await?),
        vec![crew.id, direct.id, lobby.id]
    );
    assert_eq!(
        ids(by_id().filter(Thread::visible_to(None)?).get().await?),
        vec![lobby.id]
    );
    assert_eq!(
        ids(by_id().filter(Thread::between(&ada, &bob)?).get().await?),
        vec![direct.id]
    );
    assert_eq!(
        ids(by_id().filter(Thread::for_context(&acme)?).get().await?),
        vec![crew.id]
    );
    assert_eq!(
        ids(by_id().filter(Thread::without_context()).get().await?),
        vec![direct.id, lobby.id]
    );

    let mut trashed = lobby.clone();
    trashed.trash().await?;
    assert!(trashed.trashed());
    assert_eq!(ids(by_id().filter(Thread::only_trashed()).get().await?), vec![lobby.id]);
    assert_eq!(
        ids(by_id().filter(Thread::kept()).get().await?),
        vec![crew.id, direct.id]
    );
    trashed.restore().await?;
    assert!(!trashed.trashed());

    assert_eq!(crew.model_ref(), ModelRef::new(Thread::META.morph, crew.id));
    assert!(crew.can_manage(&ada).await?);
    assert!(!crew.can_manage(&bob).await?);
    assert!(!crew.is_in_context(None));
    assert!(direct.is_in_context(None));

    let doomed = messages()
        .start("Doomed")
        .with_participants([ada.clone()])
        .create()
        .await?;
    messages().send(&doomed, Some(&ada), "bye").await?;
    let doomed_id = doomed.id;
    doomed.force_delete().await?;
    assert_eq!(Message::query().filter(Message::in_thread(doomed_id)).count().await?, 0);
    assert_eq!(
        Participant::query()
            .filter(Participant::in_thread(doomed_id))
            .count()
            .await?,
        0
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_conditions_select_participants_and_messages(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    let first = messages().send(&crew, Some(&ada), "one").await?;
    let second = messages().send(&crew, Some(&ada), "two").await?;

    let unread = Participant::query()
        .filter(Participant::in_thread(crew.id))
        .filter(Participant::unread())
        .count()
        .await?;
    assert_eq!(unread, 2);
    let mut bob_row = crew
        .participation_of(&bob)
        .await?
        .ok_or_else(|| laravel::Error::msg("bob"))?;
    assert!(bob_row.has_unread().await?);
    bob_row.mark_as_read().await?;
    assert!(!bob_row.has_unread().await?);
    let read = Participant::query()
        .filter(Participant::read_up_to(&second))
        .count()
        .await?;
    assert_eq!(read, 1);
    let of = Participant::query().filter(Participant::of(&bob)?).count().await?;
    assert_eq!(of, 1);

    messages().thread(&crew).participants().leave(&bob).await?;
    assert_eq!(
        Participant::query().filter(Participant::only_trashed()).count().await?,
        1
    );
    let left = Participant::query()
        .filter(Participant::only_trashed())
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("left"))?;
    assert!(left.trashed());

    let unsent = messages().message(&first).delete(Some(&ada)).await?;
    assert!(unsent.trashed());
    assert_eq!(Message::query().filter(Message::only_trashed()).count().await?, 1);
    assert_eq!(Message::query().filter(Message::unread_for(&ada)?).count().await?, 0);

    // A participation whose thread went missing says so.
    let mut orphan = Participant::factory().of(&ada).create().await?;
    Thread::query()
        .find(orphan.thread_id)
        .await?
        .ok_or_else(|| laravel::Error::msg("thread"))?
        .force_delete()
        .await?;
    let missing = orphan.mark_as_read().await;
    assert!(missing.is_err(), "{missing:?}");
    Ok(())
}
