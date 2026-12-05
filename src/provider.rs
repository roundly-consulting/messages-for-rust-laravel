//! The service provider: config, translations, the API, the thread context, the migrations, the
//! listeners and the `messages:prune` command.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::embed::Embedded;
use laravel::foundation::ServiceProvider;
use media_library_for_rust_laravel::ModelRegistry;
use package_toolkit_for_rust_laravel::{reference, translation};

use crate::NAMESPACE;
use crate::config::MessagesConfig;
use crate::contract::MessagesApi;
use crate::error::MessagesError;
use crate::manager::MessagesManager;
use crate::models::Message;
use crate::notify::NotifiesParticipants;
use crate::support::context::ThreadContext;

laravel::db::migrations!(fn migrations = "database/migrations");

static LANG: Embedded = laravel::embed!("resources/lang");

/// Registers the package. Media-library's provider must know the message model, which owns the
/// attachments:
///
/// ```no_run
/// # use laravel::prelude::*;
/// # use media_library_for_rust_laravel::MediaLibraryServiceProvider;
/// # use messages_for_rust_laravel::{Message, MessagesServiceProvider};
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(MediaLibraryServiceProvider::default().model::<Message>());
///     providers.add(MessagesServiceProvider);
/// });
/// # let _ = app;
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct MessagesServiceProvider;

impl ServiceProvider for MessagesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        translation::register(NAMESPACE, &LANG);
        reference::register_default(app);
        app.instance(ThreadContext::default());
        app.instance_as(Arc::new(MessagesManager) as Arc<dyn MessagesApi>);
        if app.config().section::<MessagesConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config().section::<MessagesConfig>().clone();
        config.validate().map_err(MessagesError::InvalidConfiguration)?;
        let models = app.resolve::<ModelRegistry>().await.ok();
        if models.is_none_or(|models| models.get(<Message as laravel::model::Model>::META.morph).is_none()) {
            return Err(laravel::Error::msg(
                "messages: register the message model with media-library's provider \
                 (MediaLibraryServiceProvider::default().model::<Message>()): it owns the attachments",
            ));
        }
        if config.notifications && app.resolve::<dyn NotifiesParticipants>().await.is_err() {
            return Err(laravel::Error::msg(
                "messages: MESSAGES_NOTIFICATIONS is on, but no NotifiesParticipants is registered \
                 to deliver them",
            ));
        }
        Ok(())
    }
}
