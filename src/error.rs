//! The package's one error type, with the PHP twin's exception messages (translated, en + sk).

use media_library_for_rust_laravel::MediaError;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use package_toolkit_for_rust_laravel::translation;

use crate::enums::ParticipantRole;

/// What an actor tried to do, as the permission messages phrase it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Join a thread themselves.
    JoinThread,
    /// Send a message.
    SendMessages,
    /// Add someone else.
    AddParticipants,
    /// Remove someone else (the manage check).
    RemoveParticipants,
    /// Remove this particular participant (the rank check).
    RemoveParticipant,
    /// Change a role.
    ChangeRoles,
    /// Hand ownership on.
    TransferOwnership,
    /// Rename the thread.
    RenameThread,
    /// Archive the thread.
    ArchiveThread,
    /// Unsend a message.
    DeleteMessage,
    /// Edit a message.
    EditMessage,
}

impl Action {
    /// The translation key of its phrase.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::JoinThread => "messages::messages.permissions.actions.join-thread",
            Self::SendMessages => "messages::messages.permissions.actions.send-messages",
            Self::AddParticipants => "messages::messages.permissions.actions.add-participants",
            Self::RemoveParticipants => "messages::messages.permissions.actions.remove-participants",
            Self::RemoveParticipant => "messages::messages.permissions.actions.remove-participant",
            Self::ChangeRoles => "messages::messages.permissions.actions.change-roles",
            Self::TransferOwnership => "messages::messages.permissions.actions.transfer-ownership",
            Self::RenameThread => "messages::messages.permissions.actions.rename-thread",
            Self::ArchiveThread => "messages::messages.permissions.actions.archive-thread",
            Self::DeleteMessage => "messages::messages.permissions.actions.delete-message",
            Self::EditMessage => "messages::messages.permissions.actions.edit-message",
        }
    }
}

/// Everything the messages API can fail with. Each variant is one of the PHP twin's exception
/// factories (named in its doc), with the same message.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum MessagesError {
    /// `ParticipationException::notAParticipant()`: the model isn't a current participant.
    #[error("{}", line("participation.not-a-participant", &[("participant", &name(.0))]))]
    #[status(403)]
    NotAParticipant(ModelRef),

    /// `ParticipationException::ownershipOnlyByTransfer()`.
    #[error("{}", line("participation.ownership-by-transfer", &[]))]
    #[status(422)]
    OwnershipOnlyByTransfer,

    /// `ParticipationException::ownerMustTransferFirst()`: the owner can't leave others behind.
    #[error("{}", line("participation.owner-must-transfer", &[]))]
    #[status(422)]
    OwnerMustTransferFirst,

    /// `ParticipationException::notTheOwner()`: the current owner named isn't the owner.
    #[error("{}", line("participation.not-the-owner", &[("participant", &name(.0))]))]
    #[status(403)]
    NotTheOwner(ModelRef),

    /// `ParticipationException::directThreadHasNoRoles()`.
    #[error("{}", line("participation.direct-has-no-roles", &[]))]
    #[status(422)]
    DirectThreadHasNoRoles,

    /// `ParticipationException::directThreadIsClosed()`: a direct thread takes nobody new.
    #[error("{}", line("participation.direct-is-closed", &[]))]
    #[status(422)]
    DirectThreadIsClosed,

    /// `ParticipationException::directThreadTakesTwo()`.
    #[error("{}", line("participation.direct-takes-two", &[]))]
    #[status(422)]
    DirectThreadTakesTwo,

    /// `ParticipationException::inAnotherThread()`: a participant row of another thread.
    #[error("{}", line("scope.participant-in-another-thread", &[("participant", &.0.to_string())]))]
    #[status(422)]
    ParticipantInAnotherThread(crate::MessagingId),

    /// `ParticipationException::threadMissing()`: the participant's thread is gone.
    #[error("{}", line("participation.thread-missing", &[("participant", &.0.to_string())]))]
    #[status(404)]
    ThreadMissing(crate::MessagingId),

    /// `UnauthorizedMessagingAction::for()`.
    #[error("{}", line("permissions.unauthorized", &[("actor", &name(actor)), ("action", &phrase(action.key()))]))]
    #[status(403)]
    Unauthorized {
        /// Who tried.
        actor: ModelRef,
        /// What they tried.
        action: Action,
    },

    /// `UnauthorizedMessagingAction::requiresRole()`.
    #[error(
        "{}",
        line(
            "permissions.requires-role",
            &[("actor", &name(actor)), ("role", &role_phrase(*role)), ("action", &phrase(action.key()))]
        )
    )]
    #[status(403)]
    RequiresRole {
        /// Who tried.
        actor: ModelRef,
        /// The role it takes.
        role: ParticipantRole,
        /// What they tried.
        action: Action,
    },

    /// `MessageException::notInThread()`: a message of another thread.
    #[error("{}", line("scope.message-in-another-thread", &[("message", &.0.to_string())]))]
    #[status(422)]
    MessageInAnotherThread(crate::MessagingId),

    /// `MessageException::replyAcrossThreads()`: the parent is missing or in another thread.
    #[error("{}", line("reply.cross-thread", &[]))]
    #[status(422)]
    ReplyAcrossThreads,

    /// `MessageException::alreadyDeleted()`: an unsent message can't change.
    #[error("Message [{0}] has been deleted and can no longer be modified.")]
    #[status(409)]
    AlreadyDeleted(crate::MessagingId),

    /// `MessageException::attachmentIsNotAnImage()`.
    #[error("A preview URL can only be generated for an image attachment.")]
    #[status(422)]
    AttachmentIsNotAnImage,

    /// `ThreadContextException::outsideCurrentContext()`: the thread belongs to another context.
    #[error("{}", line("context.outside-current", &[("thread", &.0.to_string())]))]
    #[status(403)]
    OutsideCurrentContext(crate::MessagingId),

    /// `ThreadContextException::mismatch()`: a thread started for a context other than the
    /// current one.
    #[error("{}", line("context.mismatch", &[]))]
    #[status(403)]
    ContextMismatch,

    /// The PHP `InvalidArgumentException` of `PruneMessages`: a window under a day.
    #[error("Messages are pruned after at least 1 day, [{0}] given.")]
    #[status(422)]
    InvalidPruneWindow(i64),

    /// A host model reference whose key isn't the type the messaging columns hold
    /// (`MESSAGES_KEY_TYPE`, the build's [`HostKey`](crate::HostKey)) in its canonical spelling.
    #[error("Only {} model keys are supported, [{}#{}] given.", crate::support::keys::described(), .0.kind, .0.id)]
    #[status(422)]
    UnsupportedKey(ModelRef),

    /// A thread, message or participant that isn't stored.
    #[error("No {0} with the key [{1}] exists.")]
    #[status(404)]
    Missing(&'static str, crate::MessagingId),

    /// Media-library refused an attachment (a bad draft token, a type or size the bucket
    /// refuses). Responds 422: the status derive can't forward media-library's own status.
    /// Read it with [`MessagesError::media`].
    #[error("{0}")]
    #[status(422)]
    Media(laravel::Error),

    /// A setting the package can't run with (the PHP `InvalidConfigurationException`).
    #[error("{0}")]
    #[status(500)]
    InvalidConfiguration(ConfigError),

    /// A framework error: the database or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(laravel::Error),
}

impl From<laravel::Error> for MessagesError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl From<MediaError> for MessagesError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::Framework(inner) => Self::lift(inner),
            other => Self::Media(laravel::Error::from(other)),
        }
    }
}

impl From<ConfigError> for MessagesError {
    fn from(error: ConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl MessagesError {
    /// The package error inside a framework error (one that crossed a transaction or a
    /// listener), else the framework error itself.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        if let Some(messages) = error.downcast_ref::<Self>() {
            return messages.clone();
        }
        if error.is::<MediaError>() {
            return Self::Media(error);
        }
        Self::Framework(error)
    }

    /// Media-library's error, when it refused an attachment.
    #[must_use]
    pub fn media(&self) -> Option<&MediaError> {
        match self {
            Self::Media(error) => error.downcast_ref::<MediaError>(),
            _ => None,
        }
    }

    /// Whether a unique index refused the write (a racing direct thread).
    pub(crate) fn is_unique_violation(&self) -> bool {
        matches!(self, Self::Framework(error) if laravel::db::is_unique_violation(error))
    }
}

/// The package error as a framework error, unwrapping a framework error it wrapped, so a
/// transaction still sees a deadlock or a unique violation underneath.
pub(crate) fn framework(error: MessagesError) -> laravel::Error {
    match error {
        MessagesError::Framework(inner) => inner,
        other => laravel::Error::from(other),
    }
}

/// `type:key`, as the PHP messages name a model.
fn name(model: &ModelRef) -> String {
    format!("{}:{}", model.kind, model.id)
}

fn line(key: &str, replace: &[(&str, &str)]) -> String {
    translation::trans_with(&format!("messages::messages.{key}"), replace)
}

/// The translated phrase of `key`, or the key itself when there is none.
fn phrase(key: &str) -> String {
    translation::trans(key)
}

fn role_phrase(role: ParticipantRole) -> String {
    let key = format!("messages::messages.permissions.roles.{}", role.as_str());
    let translated = translation::trans(&key);
    if translated == key {
        role.as_str().to_owned()
    } else {
        translated
    }
}
