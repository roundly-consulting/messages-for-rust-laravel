//! Message attachments, stored by media-library in the `attachments` bucket (the PHP
//! `HasMessageMedia`).

use laravel::queue::{Queueable, job};
use laravel::time::{Dates as _, Moment, ToSpan as _};
use media_library_for_rust_laravel::data::Visibility;
use media_library_for_rust_laravel::{
    HasMedia, Media, MediaBucket, MediaBuckets, ModelRef, TemporaryUrlOptions, media_library,
};

use crate::config::MessagesConfig;
use crate::error::{MessagesError, framework};
use crate::models::Message;

impl HasMedia for Message {
    fn register_media_buckets_with(buckets: &mut MediaBuckets, config: &laravel::config::Config) {
        let config = config.get::<MessagesConfig>().cloned().unwrap_or_default();
        buckets.add(bucket(&config));
    }

    fn media_owner(&self) -> media_library_for_rust_laravel::ModelRef {
        self.model_ref()
    }
}

/// The attachments bucket the settings describe.
pub(crate) fn bucket(config: &MessagesConfig) -> MediaBucket {
    let private = config.attachments_are_private();
    let mut bucket = MediaBucket::new(config.attachments_bucket()).with_visibility(if private {
        Visibility::Private
    } else {
        Visibility::Public
    });
    if !config.accepted_mime_types.0.is_empty() {
        bucket = bucket.accepts_mime_types(config.accepted_mime_types.0.clone());
    }
    if let Some(bytes) = config.max_file_size.0 {
        bucket = bucket.max_file_size(bytes);
    }
    if let Some(disk) = config.disk() {
        bucket = bucket.use_disk(disk);
    } else if private {
        let disk = config.private_disk();
        bucket = bucket.use_disk(disk).storing_variants_on_disk(disk);
    }
    bucket.responsive_widths(config.responsive_widths.0.clone())
}

fn bucket_name() -> String {
    MessagesConfig::current().attachments_bucket().to_owned()
}

/// Deletes `message`'s attachments, when `MESSAGES_MEDIA_CLEANUP_ON_FORCE_DELETE` is on.
pub(crate) async fn clear_attachments(message: &Message) -> Result<(), MessagesError> {
    if !MessagesConfig::current().cleanup_on_force_delete {
        return Ok(());
    }
    clear_attachments_of(message.model_ref()).await
}

/// Deletes the attachments of the message `message` names, whatever the cleanup setting.
pub(crate) async fn clear_attachments_of(message: ModelRef) -> Result<(), MessagesError> {
    media_library().await?.clear(Some(message), &bucket_name()).await?;
    Ok(())
}

/// Queues the variants of `message`'s image attachments.
pub(crate) async fn warm(message: &Message) -> Result<(), MessagesError> {
    for media in attachments(message).await? {
        if media.is_image() {
            WarmAttachmentVariants { media_id: media.id }.dispatch().await?;
        }
    }
    Ok(())
}

/// `message`'s attachments, in order.
pub(crate) async fn attachments(message: &Message) -> Result<Vec<Media>, MessagesError> {
    Ok(media_library()
        .await?
        .media_of(Some(message.model_ref()), &bucket_name())
        .await?)
}

/// The longest URL lifetime honoured: a hundred years, so the expiry stays a valid date.
const LONGEST_LIFETIME: u64 = 100 * 365 * 24 * 60;

/// The expiry of attachment URLs: `MESSAGES_MEDIA_TEMPORARY_URL_LIFETIME` minutes from now, or
/// media-library's default.
fn expiry() -> Option<Moment> {
    MessagesConfig::current().temporary_url_lifetime.0.map(|minutes| {
        let minutes = i64::try_from(minutes.min(LONGEST_LIFETIME)).unwrap_or_default();
        Moment::from(laravel::now().plus(minutes.minutes()))
    })
}

/// A temporary URL of `media` (`variant` `""`: the original); a download URL with `download`.
pub(crate) async fn url(media: &Media, variant: &str, download: bool) -> Result<String, MessagesError> {
    Ok(media_library()
        .await?
        .temporary_url(media, variant, expiry(), TemporaryUrlOptions { download, name: None })
        .await?)
}

/// Generates an attachment's variants (the missing ones) on the queue.
#[derive(Debug, Clone, Queueable)]
pub struct WarmAttachmentVariants {
    /// The media's key.
    pub media_id: i64,
}

#[job(name = "messages.warm-attachment-variants")]
impl WarmAttachmentVariants {
    async fn handle(self) -> laravel::Result<()> {
        let Some(media) = Media::query().find(self.media_id).await? else {
            return Ok(());
        };
        if media.deleted_at.is_some() {
            return Ok(());
        }
        media_library()
            .await?
            .regenerate(media, Vec::new(), false)
            .await
            .map_err(|error| framework(MessagesError::from(error)))?;
        Ok(())
    }
}

impl Message {
    /// Its attachments, in order.
    ///
    /// # Errors
    ///
    /// A media-library or database error.
    pub async fn attachments(&self) -> Result<Vec<Media>, MessagesError> {
        attachments(self).await
    }

    /// Its image attachments.
    ///
    /// # Errors
    ///
    /// A media-library or database error.
    pub async fn image_attachments(&self) -> Result<Vec<Media>, MessagesError> {
        Ok(attachments(self).await?.into_iter().filter(Media::is_image).collect())
    }

    /// Its other attachments.
    ///
    /// # Errors
    ///
    /// A media-library or database error.
    pub async fn file_attachments(&self) -> Result<Vec<Media>, MessagesError> {
        Ok(attachments(self)
            .await?
            .into_iter()
            .filter(|media| !media.is_image())
            .collect())
    }

    /// Whether it has attachments.
    ///
    /// # Errors
    ///
    /// A media-library or database error.
    pub async fn has_attachments(&self) -> Result<bool, MessagesError> {
        Ok(!attachments(self).await?.is_empty())
    }

    /// A temporary URL of an attachment (`variant` `""`: the original), valid for
    /// `MESSAGES_MEDIA_TEMPORARY_URL_LIFETIME` minutes.
    ///
    /// # Errors
    ///
    /// A media-library error.
    pub async fn attachment_url(&self, media: &Media, variant: &str) -> Result<String, MessagesError> {
        url(media, variant, false).await
    }

    /// A temporary URL that downloads an attachment.
    ///
    /// # Errors
    ///
    /// A media-library error.
    pub async fn attachment_download_url(&self, media: &Media, variant: &str) -> Result<String, MessagesError> {
        url(media, variant, true).await
    }

    /// A temporary URL of an image attachment, to show it inline.
    ///
    /// # Errors
    ///
    /// [`MessagesError::AttachmentIsNotAnImage`] for another file, or a media-library error.
    pub async fn attachment_preview_url(&self, media: &Media, variant: &str) -> Result<String, MessagesError> {
        if !media.is_image() {
            return Err(MessagesError::AttachmentIsNotAnImage);
        }
        url(media, variant, false).await
    }

    /// The attachments bucket.
    #[must_use]
    pub fn attachments_bucket(&self) -> String {
        bucket_name()
    }
}
