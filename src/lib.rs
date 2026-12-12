//! Messages between your models for Laravel Rust: direct and group threads, roles, read receipts,
//! unread counts, attachments, broadcasting and pruning. The Rust twin of
//! `roundly-consulting/messages-for-laravel`: the same tables, wire shapes and messages.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`messages()`]: the facade stand-in, with fluent builders and handles over the
//!   [`MessagesApi`] in the container (a test can swap in [`MessagesFake`]);
//! - [`MessagesManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Register the provider, with media-library's (attachments are media):
//!
//! ```no_run
//! # use laravel::prelude::*;
//! # use media_library_for_rust_laravel::MediaLibraryServiceProvider;
//! # use messages_for_rust_laravel::{Message, MessagesServiceProvider};
//! let app = Application::configure().with_providers(|providers| {
//!     providers.add(MediaLibraryServiceProvider::default().model::<Message>());
//!     providers.add(MessagesServiceProvider);
//! });
//! # let _ = app;
//! ```

pub mod actions;
mod channels;
mod commands;
mod config;
mod contract;
pub mod data;
mod enums;
mod error;
mod events;
mod fake;
mod helper;
mod listeners;
mod manager;
mod media;
mod models;
mod notify;
mod provider;
pub mod resources;
mod support;
mod traits;

pub use channels::register_channels;
pub use config::{List, MessagesConfig, Positive, Widths};
pub use contract::MessagesApi;
pub use enums::{MessageType, MessagingOperation, ParticipantRole};
/// The enum helpers (`label()`, `to_options()`) of the public enums.
pub use enums_for_rust_laravel::Helpers;
pub use error::{Action, MessagesError};
pub use events::{
    MessageDeleted, MessageEdited, MessageSent, MessagingBroadcast, ParticipantJoined, ParticipantLeft,
    ParticipantTyping, ThreadArchived, ThreadCreated, ThreadRead, ThreadRenamed,
};
pub use fake::MessagesFake;
pub use helper::{
    ChannelsHandle, MessageHandle, Messages, ParticipantsHandle, PendingMessage, PendingThread, ThreadHandle, api,
    messages,
};
pub use manager::MessagesManager;
pub use media::WarmAttachmentVariants;
pub use models::{Message, MessageFactory, Participant, ParticipantFactory, Thread, ThreadFactory};
pub use notify::{NewMessageNotification, NewMessagePayload, NotifiesParticipants};
pub use package_toolkit_for_rust_laravel::async_trait;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey, RenderReference};
pub use provider::MessagesServiceProvider;
pub use support::context::{ResolvesThreadContext, ThreadContext, without_context_scope};
pub use support::keys::{HostKey, MessagingId, host_key_type, primary_key_type};
pub use traits::HasMessaging;

/// The translation namespace: `messages::messages.preview.deleted`.
pub const NAMESPACE: &str = "messages";
