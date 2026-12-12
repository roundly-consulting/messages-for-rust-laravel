//! The settings and wiring the application refuses to boot with.

mod common;

use std::sync::Arc;

use messages_for_rust_laravel::{
    MessagesConfig, MessagesServiceProvider, ModelRef, NewMessageNotification, NotifiesParticipants, host_key_type,
    primary_key_type,
};
use package_toolkit_for_rust_laravel::async_trait;

#[laravel::test]
async fn the_defaults_boot() {
    common::create().boot().await.unwrap_or_else(|error| panic!("{error}"));
}

#[laravel::test]
async fn an_invalid_setting_stops_the_boot() {
    // A key type other than the one this build stores.
    let other = |built: &str| match built {
        "bigint" => "uuid",
        "uuid" => "ulid",
        _ => "bigint",
    };
    for (key, value) in [
        ("MESSAGES_KEY_TYPE", other(host_key_type())),
        ("MESSAGES_PRIMARY_KEY_TYPE", other(primary_key_type())),
        ("MESSAGES_KEY_TYPE", "uiid"),
        ("MESSAGES_MEDIA_VISIBILITY", "privat"),
    ] {
        let booted = common::configure().with_env(key, value).create().boot().await;
        assert!(booted.is_err(), "{key}={value} booted");
    }
}

#[test]
fn an_unreadable_setting_stops_the_app() {
    for (key, value) in [
        ("MESSAGES_MEDIA_MAX_FILE_SIZE", "5MB"),
        ("MESSAGES_MEDIA_MAX_FILE_SIZE", "0"),
        ("MESSAGES_MEDIA_RESPONSIVE_WIDTHS", "320,wide"),
        ("MESSAGES_MEDIA_RESPONSIVE_WIDTHS", "320,0"),
        ("MESSAGES_PREVIEW_LENGTH", "-3"),
        ("MESSAGES_PRUNE_DAYS", "ninety"),
        ("MESSAGES_PERMISSIONS", "maybe"),
    ] {
        let created = std::panic::catch_unwind(|| common::configure().with_env(key, value).create());
        assert!(created.is_err(), "{key}={value} was read");
    }
}

#[test]
fn blank_settings_read_as_their_defaults() {
    let app = common::configure()
        .with_env("MESSAGES_MEDIA_MAX_FILE_SIZE", "")
        .with_env("MESSAGES_MEDIA_RESPONSIVE_WIDTHS", " ")
        .with_env("MESSAGES_PREVIEW_LENGTH", "")
        .with_env("MESSAGES_MEDIA_ACCEPTED_MIME_TYPES", "image/png, image/jpeg")
        .create();
    let config = app.config().section::<MessagesConfig>().clone();
    assert_eq!(config.max_file_size.0, None);
    assert_eq!(config.responsive_widths.0, None);
    assert_eq!(config.preview_length(), 120);
    assert_eq!(
        config.accepted_mime_types.0,
        vec!["image/png".to_owned(), "image/jpeg".to_owned()]
    );
}

#[laravel::test]
async fn attachments_need_the_message_registered_with_the_media_library() {
    let booted = testing_for_rust_laravel::app::configure(common::DIR, MessagesServiceProvider)
        .with_envs(common::environment(&[]))
        .create()
        .boot()
        .await;
    let error = booted.err().map_or_else(String::new, |error| error.to_string());
    assert!(error.contains("MediaLibraryServiceProvider"), "{error}");
}

struct Quiet;

#[async_trait]
impl NotifiesParticipants for Quiet {
    async fn notify(&self, _: &[ModelRef], _: &NewMessageNotification) -> laravel::Result<()> {
        Ok(())
    }
}

#[laravel::test]
async fn notifications_need_a_notifier() {
    let booted = common::configure()
        .with_env("MESSAGES_NOTIFICATIONS", "true")
        .create()
        .boot()
        .await;
    let error = booted.err().map_or_else(String::new, |error| error.to_string());
    assert!(error.contains("NotifiesParticipants"), "{error}");

    common::configure()
        .with_env("MESSAGES_NOTIFICATIONS", "true")
        .with_services(|app| {
            app.instance_as(Arc::new(Quiet) as Arc<dyn NotifiesParticipants>);
        })
        .create()
        .boot()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

#[laravel::test]
async fn the_host_may_own_the_migrations() {
    common::configure()
        .with_env("MESSAGES_RUN_MIGRATIONS", "false")
        .create()
        .boot()
        .await
        .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_settings_read_outside_an_application() {
    let config = MessagesConfig::current();
    assert_eq!(config.attachments_bucket(), "attachments");
    assert!(config.attachments_are_private());
    assert_eq!(config.disk(), None);
    assert_eq!(config.private_disk(), "local");
    assert_eq!(config.preview_length(), 120);
    assert_eq!(config.prune_days(), 90);
    assert!(config.permissions);
    assert!(!config.broadcasting);
    // The defaults name `bigint`: they validate in the integer build only.
    assert_eq!(
        config.validate().is_ok(),
        host_key_type() == "bigint" && primary_key_type() == "bigint"
    );
}
