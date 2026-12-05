//! Channel authorization for the package's private channels (the PHP
//! `Messages::channels()->register()`).

use std::collections::HashMap;

use laravel::auth::{Authenticatable, Authenticated};
use laravel::broadcast::Channels;
use laravel::model::Model;
use laravel::routing::Params;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::support::{channels, reads};

/// Registers the thread channels (a participant of the thread may listen) and the
/// per-participant channel (only that participant may listen) for users of type `U`. Call it from
/// your channel routes:
///
/// ```no_run
/// # use laravel::auth::Authenticatable;
/// # use laravel::broadcast::Channels;
/// # use laravel::model::model;
/// # #[model]
/// # #[derive(Authenticatable)]
/// # pub struct User {
/// #     pub id: i64,
/// #     #[serde(skip)]
/// #     pub password: laravel::hash::PasswordHash,
/// #     #[serde(skip)]
/// #     pub remember_token: Option<laravel::auth::RememberToken>,
/// # }
/// pub fn routes(channel: &mut Channels) {
///     messages_for_rust_laravel::register_channels::<User>(channel);
/// }
/// ```
pub fn register_channels<U>(registry: &mut Channels)
where
    U: Authenticatable + Model<Key = i64> + Clone + Send + Sync + 'static,
{
    for template in channels::thread_templates() {
        if !channels::placeholders(&template).iter().any(|key| key == "id") {
            continue;
        }
        registry.private(&template, participates::<U>);
    }
    let template = crate::MessagesConfig::current()
        .thread_per_participant_channel()
        .to_owned();
    registry.private(&template, is_own_channel::<U>);
}

fn reference<U: Model<Key = i64>>(user: &U) -> ModelRef {
    ModelRef::new(U::META.morph, RefKey::Int(*U::META.key.get(user)))
}

async fn participates<U>(
    Params(values): Params<HashMap<String, String>>,
    user: Authenticated<U>,
) -> laravel::Result<bool>
where
    U: Authenticatable + Model<Key = i64> + Clone + Send + Sync + 'static,
{
    let Some(id) = values.get("id") else {
        return Ok(false);
    };
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(false);
    }
    let Ok(id) = id.parse::<i64>() else {
        return Ok(false);
    };
    let Some(thread) = reads::scoped_thread(id).await? else {
        return Ok(false);
    };
    Ok(reads::participates(thread.id, &reference(&user.0)).await?)
}

async fn is_own_channel<U>(Params(values): Params<HashMap<String, String>>, user: Authenticated<U>) -> bool
where
    U: Authenticatable + Model<Key = i64> + Clone + Send + Sync + 'static,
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
