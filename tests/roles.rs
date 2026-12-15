//! Roles, permissions and membership: who may manage, remove, leave, rename, archive, edit and
//! delete (the PHP `RoleManagementTest`, `RemovalRankTest`, `NonParticipantActorTest`,
//! `SendAuthorizationTest` and `JoiningTest`).

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use messages_for_rust_laravel::{
    MessageType, MessagesError, ModelRef, Participant, ParticipantJoined, ParticipantLeft, ParticipantRole, Thread,
    ThreadArchived, ThreadRenamed, messages,
};

use common::r;

async fn people() -> laravel::Result<(ModelRef, ModelRef, ModelRef)> {
    Ok((
        r(&common::person(Some("Ada")).await?),
        r(&common::person(Some("Bob")).await?),
        r(&common::person(Some("Cy")).await?),
    ))
}

async fn group(owner: &ModelRef, others: &[&ModelRef]) -> Result<Thread, MessagesError> {
    messages()
        .start("Crew")
        .with_participants(std::iter::once(owner.clone()).chain(others.iter().map(|other| (*other).clone())))
        .create()
        .await
}

/// The PHP `UnauthorizedMessagingAction` (any of its named shapes) or `NotAParticipant`.
fn is_refused<T: std::fmt::Debug>(result: &Result<T, MessagesError>) -> bool {
    matches!(
        result,
        Err(MessagesError::Unauthorized { .. }
            | MessagesError::RequiresRole { .. }
            | MessagesError::NotAParticipant(_))
    )
}

async fn role(thread: &Thread, who: &ModelRef) -> laravel::Result<Option<ParticipantRole>> {
    Ok(thread.role_of(who).await?)
}

#[laravel::test(app = common::create)]
async fn the_starter_owns_a_group_thread_and_the_rest_are_members(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, _) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    assert_eq!(role(&crew, &ada).await?, Some(ParticipantRole::Owner));
    assert_eq!(role(&crew, &bob).await?, Some(ParticipantRole::Member));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_manager_sets_roles_and_a_member_cannot(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob, &cy]).await?;
    let participants = messages().thread(&crew).participants();

    let promoted = participants.set_role(&bob, ParticipantRole::Admin, Some(&ada)).await?;
    assert_eq!(promoted.role, Some(ParticipantRole::Admin));

    let refused = participants.set_role(&bob, ParticipantRole::Member, Some(&cy)).await;
    assert!(is_refused(&refused), "{refused:?}");

    let stranger = r(&common::person(Some("Dee")).await?);
    let missing = participants
        .set_role(&stranger, ParticipantRole::Admin, Some(&ada))
        .await;
    assert!(matches!(missing, Err(MessagesError::NotAParticipant(_))), "{missing:?}");

    let owner = participants.set_role(&bob, ParticipantRole::Owner, Some(&ada)).await;
    assert!(
        matches!(owner, Err(MessagesError::OwnershipOnlyByTransfer)),
        "{owner:?}"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn ownership_moves_by_transfer_only(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    let participants = messages().thread(&crew).participants();

    let refused = participants.transfer_ownership(&bob, &ada).await;
    assert!(is_refused(&refused), "{refused:?}");
    let missing = participants.transfer_ownership(&ada, &cy).await;
    assert!(matches!(missing, Err(MessagesError::NotAParticipant(_))), "{missing:?}");

    let new_owner = participants.transfer_ownership(&ada, &bob).await?;
    assert_eq!(new_owner.role, Some(ParticipantRole::Owner));
    assert_eq!(role(&crew, &ada).await?, Some(ParticipantRole::Admin));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn removal_follows_rank(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let dee = r(&common::person(Some("Dee")).await?);
    let crew = group(&ada, &[&bob, &cy, &dee]).await?;
    let participants = messages().thread(&crew).participants();
    participants.set_role(&bob, ParticipantRole::Admin, Some(&ada)).await?;
    participants.set_role(&cy, ParticipantRole::Admin, Some(&ada)).await?;

    let owner = participants.remove(&ada, Some(&bob)).await;
    assert!(is_refused(&owner), "{owner:?}");
    let fellow = participants.remove(&cy, Some(&bob)).await;
    assert!(is_refused(&fellow), "{fellow:?}");
    let by_member = participants.remove(&bob, Some(&dee)).await;
    assert!(by_member.is_err(), "{by_member:?}");

    participants.remove(&dee, Some(&bob)).await?;
    participants.remove(&cy, Some(&ada)).await?;
    assert_eq!(role(&crew, &dee).await?, None);
    assert_eq!(role(&crew, &cy).await?, None);

    let trusted = participants.remove(&ada, None).await;
    assert!(
        matches!(trusted, Err(MessagesError::OwnerMustTransferFirst)),
        "{trusted:?}"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_owner_leaves_last_or_after_a_transfer(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, _) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    let participants = messages().thread(&crew).participants();
    let left = event::fake();

    let refused = participants.leave(&ada).await;
    assert!(
        matches!(refused, Err(MessagesError::OwnerMustTransferFirst)),
        "{refused:?}"
    );

    participants.leave(&bob).await?;
    left.assert_dispatched::<ParticipantLeft>();
    participants.leave(&ada).await?;
    assert!(crew.participants().await?.is_empty());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn with_roles_off_every_participant_is_a_peer(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob, &cy]).await?;
    let participants = messages().thread(&crew).participants();
    let refused = participants.remove(&cy, Some(&bob)).await;
    assert!(refused.is_err());

    // A direct thread has no roles: either side may leave.
    let direct = messages().direct(&ada, &bob, None).await?;
    assert_eq!(role(&direct, &ada).await?, None);
    let no_roles = messages()
        .thread(&direct)
        .participants()
        .set_role(&bob, ParticipantRole::Admin, None)
        .await;
    assert!(
        matches!(no_roles, Err(MessagesError::DirectThreadHasNoRoles)),
        "{no_roles:?}"
    );
    let closed = messages().thread(&direct).participants().add(&cy, None, None).await;
    assert!(matches!(closed, Err(MessagesError::DirectThreadIsClosed)), "{closed:?}");
    messages().thread(&direct).participants().leave(&ada).await?;
    Ok(())
}

fn without_permissions() -> Application {
    common::create_with(&[("MESSAGES_PERMISSIONS", "false")])
}

#[laravel::test(app = without_permissions)]
async fn with_permissions_off_any_participant_manages(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob, &cy]).await?;
    messages().thread(&crew).rename(Some("Bob's"), Some(&bob)).await?;
    messages().thread(&crew).participants().remove(&cy, Some(&bob)).await?;
    // The owner stays put while others remain, roles or not.
    let owner = messages().thread(&crew).participants().remove(&ada, Some(&bob)).await;
    assert!(owner.is_err(), "{owner:?}");
    // A stranger still may not manage.
    let stranger = messages().thread(&crew).rename(Some("Mine"), Some(&cy)).await;
    assert!(is_refused(&stranger), "{stranger:?}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn rename_and_archive_need_a_manager(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, _) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    let events = event::fake();

    let refused = messages().thread(&crew).rename(Some("Bob's"), Some(&bob)).await;
    assert!(is_refused(&refused), "{refused:?}");
    let renamed = messages().thread(&crew).rename(Some("Crew HQ"), Some(&ada)).await?;
    assert_eq!(renamed.name.as_deref(), Some("Crew HQ"));
    events.assert_dispatched_where::<ThreadRenamed>(|event| event.previous.as_deref() == Some("Crew"));

    let refused = messages().thread(&crew).archive(Some(&bob)).await;
    assert!(refused.is_err());
    let archived = messages().thread(&crew).archive(Some(&ada)).await?;
    assert!(archived.is_archived());
    messages().thread(&archived).archive(Some(&ada)).await?;
    events.assert_dispatched_times::<ThreadArchived>(1);
    Ok(())
}

fn with_notices() -> Application {
    common::create_with(&[("MESSAGES_SYSTEM_MESSAGES", "true")])
}

#[laravel::test(app = with_notices)]
async fn system_notices_record_membership_and_renames(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    messages().thread(&crew).rename(Some("Crew HQ"), Some(&ada)).await?;
    messages()
        .thread(&crew)
        .participants()
        .add(&cy, None, Some(&ada))
        .await?;
    messages().thread(&crew).participants().leave(&cy).await?;

    let notices: Vec<String> = messages_for_rust_laravel::Message::query()
        .filter(messages_for_rust_laravel::Message::in_thread(crew.id))
        .get()
        .await?
        .into_iter()
        .filter(|message| message.kind == MessageType::System)
        .map(|message| message.preview())
        .collect();
    assert_eq!(notices.len(), 5, "{notices:?}");
    assert!(notices.iter().any(|notice| notice.contains("Crew HQ")), "{notices:?}");
    assert!(notices.iter().any(|notice| notice.contains("Cy")), "{notices:?}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_non_participant_can_never_read_or_post(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob]).await?;

    let send = messages().send(&crew, Some(&cy), "let me in").await;
    assert!(matches!(send, Err(MessagesError::Unauthorized { .. })), "{send:?}");
    let builder = messages().to(&crew).from(cy.clone()).send("let me in").await;
    assert!(builder.is_err());
    let read = messages().mark_read(&crew, &cy).await;
    assert!(matches!(read, Err(MessagesError::NotAParticipant(_))), "{read:?}");
    let typing = messages().thread(&crew).typing(&cy).await;
    assert!(typing.is_err());
    assert!(crew.participation_of(&cy).await?.is_none());

    // Removed participants are strangers again.
    messages().thread(&crew).participants().remove(&bob, Some(&ada)).await?;
    let removed = messages().send(&crew, Some(&bob), "still here").await;
    assert!(is_refused(&removed), "{removed:?}");

    // A system message has no sender, and trusted code may opt out of the check.
    messages().send(&crew, None, "notice").await?;
    messages()
        .to(&crew)
        .from(cy.clone())
        .without_participation_check()
        .send("trusted")
        .await?;
    Ok(())
}

// Integer spellings; tests/string_keys.rs covers UUID and ULID keys.
#[cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
#[laravel::test(app = common::create)]
async fn only_a_canonical_string_id_names_the_participant(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    let id = bob.int_key().unwrap_or_default();
    for spelling in [format!("0{id}"), format!("+{id}"), format!(" {id}")] {
        let padded = ModelRef::new(bob.kind.clone(), spelling.as_str());
        let refused = messages().send(&crew, Some(&padded), "it is me").await;
        assert!(
            matches!(refused, Err(MessagesError::UnsupportedKey(_))),
            "{spelling}: {refused:?}"
        );
    }
    let spelled = ModelRef::new(bob.kind.clone(), id.to_string().as_str());
    messages().send(&crew, Some(&spelled), "it is me").await?;
    assert_eq!(messages().unread_count(&spelled, Some(&crew), None).await?, 0);
    let again = messages()
        .thread(&crew)
        .participants()
        .add(&spelled, None, Some(&ada))
        .await?;
    assert_eq!(crew.participants().await?.len(), 2);
    assert_eq!(again.participant(), bob);

    let words = ModelRef::new(cy.kind.clone(), "cy");
    let refused = messages().send(&crew, Some(&words), "hello").await;
    assert!(matches!(refused, Err(MessagesError::UnsupportedKey(_))), "{refused:?}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn joining_needs_an_open_thread_or_a_manager(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    let events = event::fake();

    let refused = messages().thread(&crew).participants().add(&cy, None, Some(&cy)).await;
    assert!(refused.is_err(), "{refused:?}");
    let by_member = messages().thread(&crew).participants().add(&cy, None, Some(&bob)).await;
    assert!(by_member.is_err(), "{by_member:?}");

    let lobby = messages()
        .start("Lobby")
        .public()
        .everyone_can_join()
        .with_participant(ada.clone())
        .create()
        .await?;
    let joined: Participant = messages()
        .thread(&lobby)
        .participants()
        .add(&cy, None, Some(&cy))
        .await?;
    assert_eq!(joined.role, Some(ParticipantRole::Member));
    events.assert_dispatched::<ParticipantJoined>();

    // Joining twice keeps one row.
    messages()
        .thread(&lobby)
        .participants()
        .add(&cy, None, Some(&cy))
        .await?;
    assert_eq!(lobby.participants().await?.len(), 2);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn editing_and_unsending_belong_to_the_author_or_a_manager(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, cy) = people().await?;
    let crew = group(&ada, &[&bob, &cy]).await?;
    let from_cy = messages().send(&crew, Some(&cy), "mine").await?;

    let edit = messages().message(&from_cy).edit("yours", Some(&bob)).await;
    assert!(is_refused(&edit), "{edit:?}");
    let delete = messages().message(&from_cy).delete(Some(&bob)).await;
    assert!(delete.is_err(), "{delete:?}");

    messages()
        .thread(&crew)
        .participants()
        .set_role(&bob, ParticipantRole::Admin, Some(&ada))
        .await?;
    let unsent = messages().message(&from_cy).delete(Some(&bob)).await?;
    assert!(unsent.trashed());
    let again = messages().message(&unsent).delete(Some(&ada)).await;
    assert!(matches!(again, Err(MessagesError::AlreadyDeleted(_))), "{again:?}");

    // An author who left can no longer touch their message.
    let from_bob = messages().send(&crew, Some(&bob), "bye").await?;
    messages()
        .thread(&crew)
        .participants()
        .set_role(&bob, ParticipantRole::Member, Some(&ada))
        .await?;
    messages().thread(&crew).participants().leave(&bob).await?;
    let gone = messages().message(&from_bob).edit("still mine", Some(&bob)).await;
    assert!(gone.is_err(), "{gone:?}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn errors_read_in_the_locale(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, _) = people().await?;
    let crew = group(&ada, &[&bob]).await?;
    let Err(error) = messages().thread(&crew).rename(Some("x"), Some(&bob)).await else {
        panic!("a member renamed the thread");
    };
    let english = error.to_string();
    package_toolkit_for_rust_laravel::locale::set("sk");
    let slovak = error.to_string();
    assert_ne!(english, slovak);
    assert_eq!(laravel::Error::from(error).status().as_u16(), 403);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_role_change_holds_the_thread_lock(app: Application) -> laravel::Result<()> {
    let _ = &app;
    if common::on_sqlite()? {
        return Ok(()); // SQLite compiles no row locks.
    }
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    let queries = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = std::sync::Arc::clone(&queries);
    laravel::db::listen(move |query| {
        seen.lock().expect("lock").push(query.sql.to_lowercase());
    });
    messages()
        .thread(&crew)
        .participants()
        .set_role(&bob, ParticipantRole::Admin, Some(&ada))
        .await?;
    let queries = queries.lock().expect("lock").clone();
    let locked = queries
        .iter()
        .position(|sql| sql.contains("messaging_threads") && sql.contains("for update"));
    let written = queries
        .iter()
        .position(|sql| sql.starts_with("update") && sql.contains("messaging_participants"));
    assert!(
        matches!((locked, written), (Some(locked), Some(written)) if locked < written),
        "{queries:#?}"
    );
    Ok(())
}
