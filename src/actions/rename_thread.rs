use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Map, Value};

use crate::actions::SendMessage;
use crate::config::MessagesConfig;
use crate::data::NewMessage;
use crate::enums::MessageType;
use crate::error::{Action, MessagesError};
use crate::events::ThreadRenamed;
use crate::models::Thread;
use crate::support::{committed, keys, permissions};

/// Renames a thread (the PHP `RenameThread`), by a manager.
#[derive(Debug, Clone, Copy, Default)]
pub struct RenameThread {
    send: SendMessage,
}

impl RenameThread {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            send: SendMessage::new(),
        }
    }

    /// Renames `thread` to `name`, by `actor` (`None` skips the permission checks).
    ///
    /// # Errors
    ///
    /// A permission error, or a database error.
    pub async fn execute(
        &self,
        thread: &Thread,
        name: Option<String>,
        actor: Option<&ModelRef>,
    ) -> Result<Thread, MessagesError> {
        if let Some(actor) = actor {
            permissions::authorize_manage(thread, &keys::normalise(actor)?, Action::RenameThread).await?;
        }
        let previous = thread.name.clone();
        let mut thread = thread.clone();
        if thread.name != name {
            update!(thread { name: name.clone() }).await?;
        }
        // After the write: a failing host listener is reported, never returned (no retry
        // may store the write twice).
        committed::reported(
            ThreadRenamed {
                thread: thread.clone(),
                previous,
            }
            .dispatch()
            .await
            .map_err(MessagesError::lift),
        );
        if MessagesConfig::current().system_messages {
            let mut meta = Map::new();
            meta.insert("name".to_owned(), Value::String(name.unwrap_or_default()));
            let mut notice = NewMessage::new(&thread, "messages::messages.system.thread_renamed");
            notice.kind = MessageType::System;
            notice.meta = meta;
            // After the rename: a failing notice is reported, never returned.
            committed::reported(self.send.execute(notice).await.map(|_| ()));
        }
        Ok(thread)
    }
}
