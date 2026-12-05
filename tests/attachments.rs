//! Attachments through media-library: uploads and drafts, private storage and URLs, warming and
//! cleanup (the PHP `Feature/Media` tests).

mod common;

use std::io::Cursor;

use laravel::storage;
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::data::AddMedia;
use media_library_for_rust_laravel::{Media, media_library};
use messages_for_rust_laravel::{Message, MessagesError, ModelRef, Thread, messages};

use common::r;

fn png() -> Vec<u8> {
    let image = image::RgbImage::from_fn(4, 4, |x, y| {
        image::Rgb([u8::try_from(x * 40).unwrap_or(0), 20, u8::try_from(y * 40).unwrap_or(0)])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap_or_else(|error| panic!("{error}"));
    bytes
}

async fn crew() -> laravel::Result<(ModelRef, Thread)> {
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let thread = messages()
        .start("Crew")
        .with_participants([ada.clone(), bob])
        .create()
        .await?;
    Ok((ada, thread))
}

async fn media_count() -> laravel::Result<u64> {
    Media::query().count().await
}

#[laravel::test(app = common::create)]
async fn uploads_are_private_attachments_with_signed_urls(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let disk = storage::fake("local")?;
    let (ada, thread) = crew().await?;
    let message = messages()
        .to(&thread)
        .from(ada.clone())
        .attach(AddMedia::from_bytes(png(), "photo.png"))
        .attach(AddMedia::from_bytes(b"%PDF-1.4 hello".to_vec(), "plan.pdf"))
        .send("See these")
        .await?;

    assert!(message.has_attachments().await?);
    assert_eq!(message.attachments().await?.len(), 2);
    let images = message.image_attachments().await?;
    let files = message.file_attachments().await?;
    assert_eq!((images.len(), files.len()), (1, 1));
    assert_eq!(message.attachments_bucket(), "attachments");
    assert_eq!(images[0].disk, "local");
    assert!(
        disk.exists(&format!("{}/{}", images[0].directory(), images[0].file_name))
            .await?
    );

    let url = message.attachment_url(&images[0], "").await?;
    assert!(url.contains("signature="), "{url}");
    let download = message.attachment_download_url(&files[0], "").await?;
    assert!(download.contains("signature="), "{download}");
    message.attachment_preview_url(&images[0], "").await?;
    let not_an_image = message.attachment_preview_url(&files[0], "").await;
    assert!(
        matches!(not_an_image, Err(MessagesError::AttachmentIsNotAnImage)),
        "{not_an_image:?}"
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn drafts_bind_to_the_message(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("local")?;
    storage::fake("public")?;
    let (ada, thread) = crew().await?;
    let draft = media_library()
        .await?
        .add(AddMedia::from_bytes(png(), "draft.png").as_draft())
        .await?;
    let message = messages()
        .to(&thread)
        .from(ada.clone())
        .with_attachment(draft.draft_token.clone().unwrap_or_default())
        .send("from a draft")
        .await?;
    assert_eq!(message.attachments().await?.len(), 1);

    let unknown = messages()
        .to(&thread)
        .from(ada)
        .with_attachments(["no-such-token".to_owned()])
        .send("bad token")
        .await;
    assert!(matches!(unknown, Err(MessagesError::Media(_))), "{unknown:?}");
    assert_eq!(Message::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn deleting_for_good_clears_the_attachments(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let (ada, thread) = crew().await?;
    let message = messages()
        .to(&thread)
        .from(ada.clone())
        .attach(AddMedia::from_bytes(png(), "photo.png"))
        .send("one")
        .await?;
    let unsent = messages().message(&message).delete(Some(&ada)).await?;
    assert_eq!(media_count().await?, 1, "an unsend keeps the files");
    unsent.force_delete().await?;
    assert_eq!(media_count().await?, 0);

    messages()
        .to(&thread)
        .from(ada.clone())
        .attach(AddMedia::from_bytes(png(), "photo.png"))
        .send("two")
        .await?;
    app.travel(100.days());
    assert_eq!(messages().prune(Some(90), None).await?, 1);
    assert_eq!(media_count().await?, 0);
    Ok(())
}

fn keep_files() -> Application {
    common::create_with(&[("MESSAGES_MEDIA_CLEANUP_ON_FORCE_DELETE", "false")])
}

#[laravel::test(app = keep_files)]
async fn cleanup_can_be_turned_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("local")?;
    let (ada, thread) = crew().await?;
    let message = messages()
        .to(&thread)
        .from(ada)
        .attach(AddMedia::from_bytes(png(), "photo.png"))
        .send("one")
        .await?;
    message.force_delete().await?;
    assert_eq!(media_count().await?, 1);
    Ok(())
}

fn public_attachments() -> Application {
    common::create_with(&[
        ("MESSAGES_MEDIA_VISIBILITY", "public"),
        ("MESSAGES_MEDIA_DISK", "public"),
        ("MESSAGES_MEDIA_ACCEPTED_MIME_TYPES", "image/png"),
        ("MESSAGES_MEDIA_MAX_FILE_SIZE", "100000"),
        ("MESSAGES_MEDIA_TEMPORARY_URL_LIFETIME", "5"),
        ("MESSAGES_MEDIA_RESPONSIVE_WIDTHS", "2"),
        ("MESSAGES_MEDIA_WARM_ON_SEND", "false"),
    ])
}

#[laravel::test(app = public_attachments)]
async fn the_bucket_follows_the_settings(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let (ada, thread) = crew().await?;
    let message = messages()
        .to(&thread)
        .from(ada.clone())
        .attach(AddMedia::from_bytes(png(), "photo.png"))
        .send("public")
        .await?;
    let media = message.attachments().await?;
    assert_eq!(media[0].disk, "public");
    message.attachment_url(&media[0], "").await?;

    let refused = messages()
        .to(&thread)
        .from(ada)
        .attach(AddMedia::from_bytes(b"%PDF-1.4".to_vec(), "plan.pdf"))
        .send("not an image")
        .await;
    assert!(matches!(refused, Err(MessagesError::Media(_))), "{refused:?}");
    if let Err(error) = refused {
        assert!(error.media().is_some());
        assert_eq!(laravel::Error::from(error).status().as_u16(), 422);
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn pruning_reads_keys_in_pages_never_whole_messages(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let (ada, thread) = crew().await?;
    for body in ["one", "two", "three"] {
        messages().to(&thread).from(ada.clone()).send(body).await?;
    }
    app.travel(100.days());
    let reads = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = std::sync::Arc::clone(&reads);
    laravel::db::listen(move |query| {
        if query.read && query.sql.contains("messaging_messages") {
            seen.lock().expect("lock").push(query.sql.clone());
        }
    });

    assert_eq!(messages().prune(Some(90), None).await?, 3);

    let reads = reads.lock().expect("lock").clone();
    assert_ne!(reads.len(), 0);
    for sql in &reads {
        let plain = sql.replace(['`', '"'], "");
        assert!(
            !plain.contains("messaging_messages.*"),
            "prune must not hydrate whole messages: {sql}"
        );
    }
    Ok(())
}
