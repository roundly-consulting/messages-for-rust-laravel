//! The package settings (`MESSAGES_*`, `THREADS_*`, `REALTIME_MESSAGES`).

use std::fmt;
use std::str::FromStr;

use laravel::config::Section;
use laravel::context::Context;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};

/// The package's settings, read from the environment (the PHP twin's `config/messages.php`).
///
/// The PHP twin's env names are kept (`MESSAGES_PRUNE_DAYS`, `THREADS_PUBLIC`,
/// `REALTIME_MESSAGES`, …). Settings it keeps in the config file without an env variable read
/// `MESSAGES_<KEY>` here (`MESSAGES_MEDIA_WARM_ON_SEND`,
/// `MESSAGES_BROADCASTING_MESSAGES_CHANNEL`, …); hosts may also change them in code with
/// `config.section_mut::<MessagesConfig>()`. A blank value is not set, so the default applies.
/// Every value is checked when the application boots, so a typo stops it instead of quietly
/// falling back.
// One flag per PHP setting: the twin's config keys, not a state machine.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Section)]
pub struct MessagesConfig {
    /// Run the package migrations (`MESSAGES_RUN_MIGRATIONS`); off when the host owns them.
    #[env("MESSAGES_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The key type of the sender, participant and context columns (`MESSAGES_KEY_TYPE`): the type
    /// this build stores (`bigint`, or `uuid` / `ulid` with the `uuid-keys` / `ulid-keys` feature).
    #[env("MESSAGES_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// The key type of the package's own tables (`MESSAGES_PRIMARY_KEY_TYPE`): the type this build
    /// stores (`bigint`, or `uuid` / `ulid` with the `uuid-ids` / `ulid-ids` feature).
    #[env("MESSAGES_PRIMARY_KEY_TYPE", default = "bigint")]
    pub primary_key_type: String,

    /// New group threads are public unless the builder says otherwise (`THREADS_PUBLIC`).
    #[env("THREADS_PUBLIC", default = false)]
    pub public_by_default: bool,

    /// Anyone may join a new group thread unless the builder says otherwise
    /// (`THREADS_EVERYONE_CAN_JOIN`).
    #[env("THREADS_EVERYONE_CAN_JOIN", default = false)]
    pub everyone_can_join: bool,

    /// The media bucket that holds attachments (`MESSAGES_MEDIA_ATTACHMENTS_BUCKET`).
    #[env("MESSAGES_MEDIA_ATTACHMENTS_BUCKET", default = "attachments")]
    pub attachments_bucket: String,

    /// The disk attachments are stored on (`MESSAGES_MEDIA_DISK`); not set = media-library's
    /// default, or the private disk for private attachments.
    #[env("MESSAGES_MEDIA_DISK", default = "")]
    pub media_disk: String,

    /// The disk private attachments (and their variants) land on when no disk is set
    /// (`MESSAGES_MEDIA_PRIVATE_DISK`).
    #[env("MESSAGES_MEDIA_PRIVATE_DISK", default = "local")]
    pub media_private_disk: String,

    /// The attachments' visibility (`MESSAGES_MEDIA_VISIBILITY`: `private` or `public`).
    #[env("MESSAGES_MEDIA_VISIBILITY", default = "private")]
    pub media_visibility: String,

    /// The mime types an attachment may have (`MESSAGES_MEDIA_ACCEPTED_MIME_TYPES`, a comma
    /// list); not set = any.
    #[env("MESSAGES_MEDIA_ACCEPTED_MIME_TYPES", default = "")]
    pub accepted_mime_types: List,

    /// The largest attachment in bytes (`MESSAGES_MEDIA_MAX_FILE_SIZE`, at least 1); not set =
    /// media-library's limit.
    #[env("MESSAGES_MEDIA_MAX_FILE_SIZE", default = "")]
    pub max_file_size: Positive,

    /// The responsive widths of image attachments (`MESSAGES_MEDIA_RESPONSIVE_WIDTHS`, a comma
    /// list of positive integers); not set = media-library's default ladder.
    #[env("MESSAGES_MEDIA_RESPONSIVE_WIDTHS", default = "")]
    pub responsive_widths: Widths,

    /// Generate the image attachments' variants on a queue once a message is sent
    /// (`MESSAGES_MEDIA_WARM_ON_SEND`).
    #[env("MESSAGES_MEDIA_WARM_ON_SEND", default = true)]
    pub warm_on_send: bool,

    /// How long an attachment URL stays valid, in minutes
    /// (`MESSAGES_MEDIA_TEMPORARY_URL_LIFETIME`, at least 1); not set = media-library's default.
    #[env("MESSAGES_MEDIA_TEMPORARY_URL_LIFETIME", default = "")]
    pub temporary_url_lifetime: Positive,

    /// Delete a message's attachments with it when it is deleted for good
    /// (`MESSAGES_MEDIA_CLEANUP_ON_FORCE_DELETE`).
    #[env("MESSAGES_MEDIA_CLEANUP_ON_FORCE_DELETE", default = true)]
    pub cleanup_on_force_delete: bool,

    /// Write system notices (joined, left, renamed) into the thread (`MESSAGES_SYSTEM_MESSAGES`).
    #[env("MESSAGES_SYSTEM_MESSAGES", default = false)]
    pub system_messages: bool,

    /// Enforce participant roles on group threads (`MESSAGES_PERMISSIONS`).
    #[env("MESSAGES_PERMISSIONS", default = true)]
    pub permissions: bool,

    /// Notify the other participants of a new message through the host's notifier
    /// (`MESSAGES_NOTIFICATIONS`).
    #[env("MESSAGES_NOTIFICATIONS", default = false)]
    pub notifications: bool,

    /// The longest preview, in characters (`MESSAGES_PREVIEW_LENGTH`, at least 1).
    #[env("MESSAGES_PREVIEW_LENGTH", default = "")]
    pub preview_length: Positive,

    /// The default retention of `messages:prune`, in days (`MESSAGES_PRUNE_DAYS`, at least 1).
    #[env("MESSAGES_PRUNE_DAYS", default = "")]
    pub prune_days: Positive,

    /// Broadcast threads, participants, messages and typing (`REALTIME_MESSAGES`).
    #[env("REALTIME_MESSAGES", default = false)]
    pub broadcasting: bool,

    /// The public threads' channel (`MESSAGES_BROADCASTING_THREADS_PUBLIC_CHANNEL`).
    #[env("MESSAGES_BROADCASTING_THREADS_PUBLIC_CHANNEL", default = "")]
    pub thread_public_channel: String,

    /// A participant's own channel (`MESSAGES_BROADCASTING_THREADS_PER_PARTICIPANT_CHANNEL`):
    /// `{name}`, `{alias}` or `{type}`, and `{id}`.
    #[env("MESSAGES_BROADCASTING_THREADS_PER_PARTICIPANT_CHANNEL", default = "")]
    pub thread_per_participant_channel: String,

    /// The thread-created event (`MESSAGES_BROADCASTING_THREADS_EVENTS_CREATED`).
    #[env("MESSAGES_BROADCASTING_THREADS_EVENTS_CREATED", default = "")]
    pub thread_created_event: String,

    /// The participants' channel (`MESSAGES_BROADCASTING_PARTICIPANTS_CHANNEL`), `{id}` = the thread.
    #[env("MESSAGES_BROADCASTING_PARTICIPANTS_CHANNEL", default = "")]
    pub participants_channel: String,

    /// A participant joined (`MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_CREATED`).
    #[env("MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_CREATED", default = "")]
    pub participant_created_event: String,

    /// A participant changed: read or role (`MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_UPDATED`).
    #[env("MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_UPDATED", default = "")]
    pub participant_updated_event: String,

    /// A participant left (`MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_TRASHED`).
    #[env("MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_TRASHED", default = "")]
    pub participant_trashed_event: String,

    /// A participant came back (`MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_RESTORED`).
    #[env("MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_RESTORED", default = "")]
    pub participant_restored_event: String,

    /// A participant row was deleted for good (`MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_DELETED`).
    #[env("MESSAGES_BROADCASTING_PARTICIPANTS_EVENTS_DELETED", default = "")]
    pub participant_deleted_event: String,

    /// The typing event (`MESSAGES_BROADCASTING_TYPING_EVENT`).
    #[env("MESSAGES_BROADCASTING_TYPING_EVENT", default = "")]
    pub typing_event: String,

    /// The messages' channel (`MESSAGES_BROADCASTING_MESSAGES_CHANNEL`), `{id}` = the thread.
    #[env("MESSAGES_BROADCASTING_MESSAGES_CHANNEL", default = "")]
    pub messages_channel: String,

    /// A message was sent (`MESSAGES_BROADCASTING_MESSAGES_EVENTS_CREATED`).
    #[env("MESSAGES_BROADCASTING_MESSAGES_EVENTS_CREATED", default = "")]
    pub message_created_event: String,

    /// A message was edited (`MESSAGES_BROADCASTING_MESSAGES_EVENTS_UPDATED`).
    #[env("MESSAGES_BROADCASTING_MESSAGES_EVENTS_UPDATED", default = "")]
    pub message_updated_event: String,

    /// A message was unsent (`MESSAGES_BROADCASTING_MESSAGES_EVENTS_TRASHED`).
    #[env("MESSAGES_BROADCASTING_MESSAGES_EVENTS_TRASHED", default = "")]
    pub message_trashed_event: String,

    /// An unsent message came back (`MESSAGES_BROADCASTING_MESSAGES_EVENTS_RESTORED`).
    #[env("MESSAGES_BROADCASTING_MESSAGES_EVENTS_RESTORED", default = "")]
    pub message_restored_event: String,

    /// A message was deleted for good (`MESSAGES_BROADCASTING_MESSAGES_EVENTS_DELETED`).
    #[env("MESSAGES_BROADCASTING_MESSAGES_EVENTS_DELETED", default = "")]
    pub message_deleted_event: String,
}

/// A model event the package broadcasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelEvent {
    Created,
    Updated,
    Trashed,
    Restored,
    Deleted,
}

impl MessagesConfig {
    /// The settings of the running application, or the defaults outside one (a config read
    /// never panics, so a helper called from a plain test or a job still answers).
    pub fn current() -> Self {
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// The settings in `config` (the one routes and events are registered with), or the
    /// defaults when the provider isn't registered.
    #[must_use]
    pub fn from_config(config: &laravel::config::Config) -> Self {
        config.get::<Self>().cloned().unwrap_or_default()
    }

    /// Checks the settings together, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a key type other than the one this build stores, a visibility other
    /// than `private` or `public`, or a blank bucket.
    pub fn validate(&self) -> Result<(), ConfigError> {
        key_type("messages.key_type", &self.key_type, crate::host_key_type(), "keys")?;
        key_type(
            "messages.primary_key_type",
            &self.primary_key_type,
            crate::primary_key_type(),
            "ids",
        )?;
        ensure_one_of(
            "messages.media.visibility",
            or_default(&self.media_visibility, "private"),
            &["private", "public"],
        )?;
        Ok(())
    }

    /// The attachments bucket; blank reads as `attachments`.
    pub fn attachments_bucket(&self) -> &str {
        or_default(&self.attachments_bucket, "attachments")
    }

    /// Whether attachments are private (the default).
    pub fn attachments_are_private(&self) -> bool {
        or_default(&self.media_visibility, "private") == "private"
    }

    /// The attachments' disk, when one is set.
    pub fn disk(&self) -> Option<&str> {
        let disk = self.media_disk.trim();
        (!disk.is_empty()).then_some(disk)
    }

    /// The private attachments' disk; blank reads as `local`.
    pub fn private_disk(&self) -> &str {
        or_default(&self.media_private_disk, "local")
    }

    /// The preview length in characters (120 when not set).
    pub fn preview_length(&self) -> usize {
        self.preview_length
            .0
            .map_or(120, |length| usize::try_from(length).unwrap_or(usize::MAX))
    }

    /// The default prune window in days (90 when not set).
    pub fn prune_days(&self) -> u64 {
        self.prune_days.0.unwrap_or(90)
    }

    /// The public threads' channel.
    pub fn thread_public_channel(&self) -> &str {
        or_default(&self.thread_public_channel, "messaging")
    }

    /// The per-participant channel template.
    pub fn thread_per_participant_channel(&self) -> &str {
        or_default(
            &self.thread_per_participant_channel,
            "messaging.participant.{name}.{id}",
        )
    }

    /// The thread-created event name.
    pub fn thread_created_event(&self) -> &str {
        or_default(&self.thread_created_event, "messaging.thread.created")
    }

    /// The participants' channel template.
    pub fn participants_channel(&self) -> &str {
        or_default(&self.participants_channel, "messaging.thread.{id}")
    }

    /// The messages' channel template.
    pub fn messages_channel(&self) -> &str {
        or_default(&self.messages_channel, "messaging.thread.{id}")
    }

    /// The typing event name.
    pub fn typing_event(&self) -> &str {
        or_default(&self.typing_event, "messaging.participant.typing")
    }

    pub(crate) fn participant_event(&self, event: ModelEvent) -> &str {
        match event {
            ModelEvent::Created => or_default(&self.participant_created_event, "messaging.participant.joined"),
            ModelEvent::Updated => or_default(&self.participant_updated_event, "messaging.participant.read"),
            ModelEvent::Trashed => or_default(&self.participant_trashed_event, "messaging.participant.left"),
            ModelEvent::Restored => or_default(&self.participant_restored_event, "messaging.participant.joined"),
            ModelEvent::Deleted => or_default(&self.participant_deleted_event, "messaging.participant.left"),
        }
    }

    pub(crate) fn message_event(&self, event: ModelEvent) -> &str {
        match event {
            ModelEvent::Created => or_default(&self.message_created_event, "messaging.message.sent"),
            ModelEvent::Updated => or_default(&self.message_updated_event, "messaging.message.updated"),
            ModelEvent::Trashed => or_default(&self.message_trashed_event, "messaging.message.unsent"),
            ModelEvent::Restored => or_default(&self.message_restored_event, "messaging.message.restored"),
            ModelEvent::Deleted => or_default(&self.message_deleted_event, "messaging.message.unsent"),
        }
    }
}

/// A key-type setting (PHP `KeyType::fromConfig`: trimmed, any case, blank = `bigint`), which must
/// be the type this build stores.
fn key_type(key: &str, value: &str, built: &str, axis: &str) -> Result<(), ConfigError> {
    let named = or_default(value, "bigint").to_ascii_lowercase();
    ensure_one_of(key, &named, &["bigint", "uuid", "ulid"])?;
    if named == built {
        return Ok(());
    }
    let hint = if named == "bigint" {
        format!("turn the `uuid-{axis}` / `ulid-{axis}` feature off for bigint")
    } else {
        format!("enable the `{named}-{axis}` feature for {named}")
    };
    Err(ConfigError::invalid(
        key,
        value,
        format!("expected {built}, the type this build stores ({hint})"),
    ))
}

fn or_default<'a>(value: &'a str, default: &'a str) -> &'a str {
    match value.trim() {
        "" => default,
        trimmed => trimmed,
    }
}

/// An optional whole number of at least 1; blank is not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Positive(pub Option<u64>);

impl FromStr for Positive {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(Self(None));
        }
        whole(value)
            .filter(|number| *number >= 1)
            .map(|number| Self(Some(number)))
            .ok_or_else(|| format!("expected a whole number of at least 1, got [{value}]"))
    }
}

impl fmt::Display for Positive {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(number) => write!(formatter, "{number}"),
            None => Ok(()),
        }
    }
}

/// A comma list of non-empty strings; blank is the empty list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct List(pub Vec<String>);

impl FromStr for List {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.trim().is_empty() {
            return Ok(Self(Vec::new()));
        }
        value
            .split(',')
            .map(|item| match item.trim() {
                "" => Err(format!("expected a list of non-empty strings, got [{value}]")),
                item => Ok(item.to_owned()),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }
}

impl fmt::Display for List {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0.join(","))
    }
}

/// A comma list of positive widths, deduplicated in order; blank is not set.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Widths(pub Option<Vec<u32>>);

impl FromStr for Widths {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.trim().is_empty() {
            return Ok(Self(None));
        }
        let mut widths: Vec<u32> = Vec::new();
        for width in value.split(',') {
            let width = whole(width.trim())
                .and_then(|width| u32::try_from(width).ok())
                .filter(|width| *width >= 1)
                .ok_or_else(|| format!("expected a list of positive integers, got [{value}]"))?;
            if !widths.contains(&width) {
                widths.push(width);
            }
        }
        Ok(Self(Some(widths)))
    }
}

impl fmt::Display for Widths {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(widths) => {
                let widths: Vec<String> = widths.iter().map(ToString::to_string).collect();
                formatter.write_str(&widths.join(","))
            }
            None => Ok(()),
        }
    }
}

/// Digits only: `+2`, `2.0` and `-1` are not whole numbers here, as in the PHP twin.
fn whole(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

macro_rules! defaults {
    ($($type:ty),*) => {$(
        impl From<&str> for $type {
            /// A default written in code.
            ///
            /// # Panics
            ///
            /// Panics on an invalid default: a bug in the package.
            fn from(value: &str) -> Self {
                match value.parse() {
                    Ok(parsed) => parsed,
                    Err(error) => panic!("the default `{value}` is invalid: {error}"),
                }
            }
        }
    )*};
}

defaults!(Positive, List, Widths);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers_are_digits_only() {
        assert_eq!("5".parse::<Positive>(), Ok(Positive(Some(5))));
        assert_eq!(" ".parse::<Positive>(), Ok(Positive(None)));
        assert!("0".parse::<Positive>().is_err());
        assert!("-1".parse::<Positive>().is_err());
        assert!("2.0".parse::<Positive>().is_err());
        assert_eq!(Positive(Some(3)).to_string(), "3");
        assert_eq!(Positive(None).to_string(), "");
    }

    #[test]
    fn lists_refuse_blank_items() {
        assert_eq!("a, b".parse::<List>(), Ok(List(vec!["a".into(), "b".into()])));
        assert_eq!("".parse::<List>(), Ok(List(Vec::new())));
        assert!("a,,b".parse::<List>().is_err());
        assert_eq!(List(vec!["a".into(), "b".into()]).to_string(), "a,b");
    }

    #[test]
    fn widths_are_positive_and_unique() {
        assert_eq!("320, 640,320".parse::<Widths>(), Ok(Widths(Some(vec![320, 640]))));
        assert_eq!("".parse::<Widths>(), Ok(Widths(None)));
        assert!("0".parse::<Widths>().is_err());
        assert!("abc".parse::<Widths>().is_err());
        assert_eq!(Widths(Some(vec![1, 2])).to_string(), "1,2");
        assert_eq!(Widths(None).to_string(), "");
    }
}
