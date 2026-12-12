//! Channel authorization for the package's private channels (the PHP
//! `Messages::channels()->register()`).

use std::collections::HashMap;

use laravel::auth::{Authenticatable, Authenticated};
use laravel::broadcast::Channels;
use laravel::config::Config;
use laravel::model::Model;
use laravel::routing::Params;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::config::MessagesConfig;
use crate::support::{channels, reads};

/// The channel authorizers: a participant of the thread may listen on the thread channels, and
/// only that participant on the per-participant channel, for users of type `U`. Hand it the
/// configuration your channel routes receive, so custom channel names
/// (`MESSAGES_BROADCASTING_*_CHANNEL`) get their authorizers too:
///
/// ```no_run
/// # use laravel::auth::Authenticatable;
/// # use laravel::model::model;
/// # #[model]
/// # #[derive(Authenticatable)]
/// # pub struct User {
/// #     pub id: messages_for_rust_laravel::HostKey,
/// #     #[serde(skip)]
/// #     pub password: laravel::hash::PasswordHash,
/// #     #[serde(skip)]
/// #     pub remember_token: Option<laravel::auth::RememberToken>,
/// # }
/// let app = laravel::Application::configure().with_routing(|routing, config| {
///     routing.channels(messages_for_rust_laravel::register_channels::<User>(config));
/// });
/// # let _ = app;
/// ```
///
/// The returned closure registers into any [`Channels`], so it composes with other channels:
/// `let messages = register_channels::<User>(config);` then `messages(channels)` inside your own
/// `routing.channels(…)` closure.
pub fn register_channels<U>(config: &Config) -> impl FnOnce(&mut Channels) + Send + 'static
where
    U: Authenticatable + Model<Key = crate::HostKey> + Clone + Send + Sync + 'static,
{
    let config = MessagesConfig::from_config(config);
    move |registry: &mut Channels| {
        for template in channels::thread_templates(&config) {
            if !channels::placeholders(&template).iter().any(|key| key == "id") {
                continue;
            }
            registry.private(&template, participates::<U>);
        }
        registry.private(config.thread_per_participant_channel(), is_own_channel::<U>);
    }
}

fn reference<U: Model<Key = crate::HostKey>>(user: &U) -> ModelRef {
    ModelRef::new(U::META.morph, *U::META.key.get(user))
}

async fn participates<U>(
    Params(values): Params<HashMap<String, String>>,
    user: Authenticated<U>,
) -> laravel::Result<bool>
where
    U: Authenticatable + Model<Key = crate::HostKey> + Clone + Send + Sync + 'static,
{
    let Some(id) = values.get("id") else {
        return Ok(false);
    };
    let Some(id) = crate::support::keys::row_id(id) else {
        return Ok(false);
    };
    let Some(thread) = reads::scoped_thread(id).await? else {
        return Ok(false);
    };
    Ok(reads::participates(thread.id, &reference(&user.0)).await?)
}

async fn is_own_channel<U>(Params(values): Params<HashMap<String, String>>, user: Authenticated<U>) -> bool
where
    U: Authenticatable + Model<Key = crate::HostKey> + Clone + Send + Sync + 'static,
{
    let config = crate::MessagesConfig::current();
    let mut filled = config.thread_per_participant_channel().to_owned();
    for key in channels::placeholders(&filled.clone()) {
        let Some(value) = values.get(&key) else {
            return false;
        };
        filled = filled.replace(&format!("{{{key}}}"), value);
    }
    let me = reference(&user.0);
    filled == channels::participant(&me.kind, &me.id.to_string())
}
