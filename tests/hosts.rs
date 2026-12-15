//! What host code touches: the `HasMessaging` trait, the fluent handles, the JSON resources and
//! their renderers, notifications and the attachment-warming job (the PHP `HasMessagingTest`,
//! `PendingBuildersTest`, `ResourcesTest`, `NoClassNamesTest`, `NewMessageNotificationTest`).

mod common;

use std::sync::{Arc, Mutex};

use laravel::queue;
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use messages_for_rust_laravel::resources::{MessageResource, ParticipantResource, ThreadResource};
use messages_for_rust_laravel::{
    HasMessaging, Message, MessageType, MessagesError, MessagesServiceProvider, ModelRef, NewMessageNotification,
    NotifiesParticipants, Participant, WarmAttachmentVariants, messages,
};
use package_toolkit_for_rust_laravel::async_trait;
use serde_json::{Map, Value, json};

use common::r;

#[laravel::test(app = common::create)]
async fn host_models_message_through_the_trait(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::person(Some("Ada")).await?;
    let bob = common::person(Some("Bob")).await?;
    let acme = r(&common::company().await?);

    let crew = ada
        .start_conversation_with([bob.messaging_ref()], Some("Crew".to_owned()), Some(acme.clone()))
        .await?;
    assert_eq!(
        crew.role_of(&ada.messaging_ref()).await?,
        Some(messages_for_rust_laravel::ParticipantRole::Owner)
    );
    let direct = ada.conversation_with(&bob.messaging_ref(), None).await?;
    assert_eq!(direct.id, bob.conversation_with(&ada.messaging_ref(), None).await?.id);

    ada.send_message_to(&crew, "Hello").await?;
    assert_eq!(bob.unread_count(None, None).await?, 1);
    assert_eq!(bob.unread_count(Some(&crew), None).await?, 1);
    assert_eq!(bob.unread_count(None, Some(&acme)).await?, 1);
    assert_eq!(
        bob.unread_threads(None)
            .await?
            .iter()
            .map(|thread| thread.id)
            .collect::<Vec<_>>(),
        vec![crew.id]
    );
    assert_eq!(bob.unread_threads(Some(&acme)).await?.len(), 1);
    bob.mark_thread_read(&crew).await?;
    assert!(bob.unread_threads(None).await?.is_empty());

    assert_eq!(ada.participations().await?.len(), 2);
    assert_eq!(ada.threads(None).await?.len(), 2);
    assert_eq!(ada.threads(Some(&acme)).await?.len(), 1);

    let cy = common::person(Some("Cy")).await?;
    let lobby = messages()
        .start("Lobby")
        .public()
        .everyone_can_join()
        .with_participants([ada.messaging_ref()])
        .create()
        .await?;
    cy.join_thread(&lobby).await?;
    assert!(cy.join_thread(&crew).await.is_err());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_builders_shape_threads_and_messages(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);

    let unnamed = messages()
        .start_unnamed()
        .private()
        .with_participants([ada.clone()])
        .create()
        .await?;
    assert_eq!(unnamed.name, None);
    assert!(!unnamed.is_public);
    let renamed = messages()
        .start("x")
        .named(Some("Plans".to_owned()))
        .with_participants([ada.clone()])
        .create()
        .await?;
    assert_eq!(renamed.name.as_deref(), Some("Plans"));
    let direct = messages()
        .start_unnamed()
        .direct()
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    assert!(direct.is_direct);

    let handle = messages().thread(&renamed);
    assert_eq!(handle.model().id, renamed.id);
    handle.mark_read(&ada).await?;

    let mut meta = Map::new();
    meta.insert("source".to_owned(), json!("import"));
    let tagged = messages()
        .to(&renamed)
        .from(ada.clone())
        .with_meta(meta)
        .send("tagged")
        .await?;
    assert_eq!(tagged.meta_value("source"), Some(&json!("import")));

    let mut params = Map::new();
    params.insert("name".to_owned(), json!("Plans"));
    let notice = messages()
        .to(&renamed)
        .as_system("messages::messages.system.thread_renamed", params)
        .send("")
        .await?;
    assert_eq!(notice.kind, MessageType::System);
    assert_eq!(notice.sender(), None);
    assert_eq!(notice.preview(), "The conversation was renamed to Plans.");

    let typed = messages()
        .to(&renamed)
        .from(ada.clone())
        .of_type(MessageType::Text)
        .send("typed")
        .await?;
    assert!(typed.is_sent_by(&ada));
    assert_eq!(messages().message(&typed).model().id, typed.id);

    // A participation row of another thread is refused.
    let other: Participant = direct
        .participation_of(&ada)
        .await?
        .ok_or_else(|| laravel::Error::msg("no participation"))?;
    let refused = messages().thread(&renamed).participants().resolve(&other);
    assert!(
        matches!(refused, Err(MessagesError::ParticipantInAnotherThread(_))),
        "{refused:?}"
    );
    let own = renamed
        .participation_of(&ada)
        .await?
        .ok_or_else(|| laravel::Error::msg("no participation"))?;
    assert_eq!(messages().thread(&renamed).participants().resolve(&own)?, ada);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn previews_truncate_long_bodies(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let thread = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    let long = "word ".repeat(60);
    let message = messages().send(&thread, Some(&ada), &long).await?;
    let preview = message.preview();
    assert!(preview.ends_with("..."), "{preview}");
    assert!(preview.chars().count() <= 123, "{preview}");
    // The held thread reads the stored pointer, so it sees the message just sent.
    assert_eq!(thread.latest_message_preview().await?, Some(preview));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn resources_render_host_models_through_the_renderer(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let acme = r(&common::company().await?);
    let thread = messages()
        .start("Crew")
        .for_context(acme)
        .with_participants([ada.clone()])
        .create()
        .await?;
    let message = messages().send(&thread, Some(&ada), "Hello").await?;

    let rendered = MessageResource::new(&message).with_sender().to_json().await?;
    assert_eq!(
        rendered["sender"],
        json!({ "id": ada.id, "type": "ContractPerson", "name": "Ada" })
    );
    let bare = MessageResource::new(&message).to_json().await?;
    assert!(bare.get("sender").is_none());
    let row = ThreadResource::inbox(&thread, &ada).with_context().to_json().await?;
    assert_eq!(row["context"]["type"], json!("Company"));
    assert_eq!(row["unread_count"], json!(0));
    let participant = thread
        .participation_of(&ada)
        .await?
        .ok_or_else(|| laravel::Error::msg("none"))?;
    let plain = ParticipantResource::new(&participant).to_json().await?;
    assert_eq!(plain["role"], json!("owner"));
    for value in [rendered, bare, row, plain] {
        testing_for_rust_laravel::json::assert_no_class_names(&value);
    }
    Ok(())
}

fn without_renderer() -> Application {
    testing_for_rust_laravel::app::configure(common::DIR, MediaLibraryServiceProvider::default().model::<Message>())
        .with_providers(|providers| {
            providers.add(MessagesServiceProvider);
        })
        .with_envs(common::environment(&[]))
        .with_migrations(common::fixture_migrations())
        .refresh_database()
        .create()
}

#[laravel::test(app = without_renderer)]
async fn the_default_renderer_sends_the_morph_name_only(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let thread = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    let row = ThreadResource::inbox(&thread, &ada).to_json().await?;
    assert_eq!(
        row["participants"][0]["participant"],
        json!({ "id": ada.id, "type": "ContractPerson" })
    );
    testing_for_rust_laravel::json::assert_no_class_names(&row);
    Ok(())
}

#[derive(Default)]
struct Recording(Mutex<Vec<(Vec<ModelRef>, Value)>>);

#[async_trait]
impl NotifiesParticipants for Recording {
    async fn notify(&self, recipients: &[ModelRef], notification: &NewMessageNotification) -> laravel::Result<()> {
        if let Ok(mut sent) = self.0.lock() {
            sent.push((recipients.to_vec(), serde_json::to_value(notification.payload())?));
        }
        Ok(())
    }
}

static NOTIFIER: std::sync::LazyLock<Arc<Recording>> = std::sync::LazyLock::new(Arc::default);

fn notifying() -> Application {
    common::configure_with(&[("MESSAGES_NOTIFICATIONS", "true")])
        .with_services(|app| {
            app.instance_as(Arc::clone(&*NOTIFIER) as Arc<dyn NotifiesParticipants>);
        })
        .create()
}

#[laravel::test(app = notifying)]
async fn notifications_reach_everyone_but_the_sender(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let cy = r(&common::person(Some("Cy")).await?);
    let thread = messages()
        .start("Crew")
        .with_participants([ada.clone(), bob.clone(), cy.clone()])
        .create()
        .await?;
    messages().thread(&thread).participants().leave(&cy).await?;
    let message = messages().send(&thread, Some(&ada), "Hello").await?;

    let sent = NOTIFIER.0.lock().map_or_default(|sent| sent.clone());
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, vec![bob.clone()]);
    assert_eq!(
        sent[0].1,
        json!({
            "message_id": message.id,
            "thread_id": thread.id,
            "preview": "Hello",
            "sender_id": ada.id,
            "sender_type": "ContractPerson",
        })
    );

    // A message alone in its thread notifies nobody.
    let alone = messages()
        .start("Solo")
        .with_participants([ada.clone()])
        .create()
        .await?;
    messages().send(&alone, Some(&ada), "echo").await?;
    assert_eq!(NOTIFIER.0.lock().map_or_default(|sent| sent.len()), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn image_attachments_are_warmed_on_the_queue(app: Application) -> laravel::Result<()> {
    let _ = &app;
    laravel::storage::fake("local")?;
    let jobs = queue::fake();
    let ada = r(&common::person(Some("Ada")).await?);
    let thread = messages()
        .start("Crew")
        .with_participants([ada.clone()])
        .create()
        .await?;
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::new(2, 2))
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .map_err(|error| laravel::Error::msg(error.to_string()))?;
    messages()
        .to(&thread)
        .from(ada.clone())
        .attach(media_library_for_rust_laravel::data::AddMedia::from_bytes(
            bytes, "a.png",
        ))
        .send("pic")
        .await?;
    jobs.assert_pushed::<WarmAttachmentVariants>();

    // The job regenerates the variants, and skips media that is gone.
    let media = media_library_for_rust_laravel::Media::query()
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no media"))?;
    WarmAttachmentVariants { media_id: media.id }.dispatch_sync().await?;
    WarmAttachmentVariants { media_id: 999 }.dispatch_sync().await?;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_default_renderer_sends_basenames_only(app: Application) -> laravel::Result<()> {
    use package_toolkit_for_rust_laravel::reference::{DefaultReference, RenderReference};
    app.swap_as(Arc::new(DefaultReference) as Arc<dyn RenderReference>);
    let person = common::person(Some("Ada")).await?;
    let ada = ModelRef::new("App\\Models\\Person", person.id);
    let crew = messages().start("Crew").create().await?;
    messages().thread(&crew).participants().add(&ada, None, None).await?;
    let sent = messages().send(&crew, Some(&ada), "Hello").await?;
    let message = MessageResource::new(&sent).with_sender().to_json().await?;
    assert_eq!(message["sender"]["type"], json!("Person"));
    let thread = ThreadResource::new(&crew).with_participants().to_json().await?;
    assert_eq!(thread["participants"][0]["participant"]["type"], json!("Person"));
    assert!(!message.to_string().contains("Models"), "{message}");
    assert!(!thread.to_string().contains("Models"), "{thread}");
    Ok(())
}
