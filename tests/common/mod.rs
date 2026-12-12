//! Host fixtures: `ContractPerson` and `Company`, with the morph names the PHP contract scenario
//! maps, a participant renderer that adds the person's name (the PHP fixture's
//! `participateAs()`), and the test application (media-library's provider knowing the message
//! model, and the messages provider).

#![allow(dead_code)]

use std::sync::Arc;

use laravel::auth::{Authenticatable, RememberToken};
use laravel::db::col;
use laravel::foundation::ApplicationBuilder;
use laravel::hash::PasswordHash;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use messages_for_rust_laravel::{HasMessaging, HostKey, Message, MessagesApi, MessagesFake, MessagesServiceProvider};
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey, RenderReference};
use serde_json::{Value, json};

laravel::db::migrations!(pub fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

/// A reference key as the build's host key type.
pub fn host_key(id: &RefKey) -> Option<HostKey> {
    id.to_string().parse().ok()
}

// The fixtures' keys follow the build's host key type, so the suite runs in every build.
#[model(table = "people", morph = "ContractPerson")]
pub struct Person {
    pub id: HostKey,
    pub name: Option<String>,
}

impl HasMessaging for Person {}

/// The same people, signed in: the channel authorization's user.
#[model(table = "people", morph = "ContractPerson")]
#[derive(Authenticatable)]
pub struct Login {
    pub id: HostKey,
    #[auth(username)]
    pub name: Option<String>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
}

#[model(table = "companies", morph = "Company")]
pub struct Company {
    pub id: HostKey,
}

/// Renders participants as `{id, type, name}` (the PHP fixture's `participateAs()`), anything
/// else as `{id, type}`.
#[derive(Debug, Default)]
pub struct PeopleRenderer;

#[async_trait]
impl RenderReference for PeopleRenderer {
    async fn render(&self, role: &str, references: &[ModelRef]) -> laravel::Result<Vec<Value>> {
        let mut rendered = Vec::new();
        for reference in references {
            if role == "messages.participant" && reference.kind == "ContractPerson" {
                let name = match host_key(&reference.id) {
                    Some(id) => Person::query()
                        .filter(col("id").eq(id))
                        .first()
                        .await?
                        .and_then(|person| person.name),
                    None => None,
                };
                rendered.push(json!({ "id": reference.id, "type": reference.kind, "name": name }));
            } else {
                rendered.push(json!({ "id": reference.id, "type": reference.kind }));
            }
        }
        Ok(rendered)
    }
}

/// The database (in-memory SQLite unless the CI leg says otherwise), the `sync` queue, and `envs`.
pub fn environment(envs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
        ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
        // The key types this build stores (the features pick them).
        (
            "MESSAGES_KEY_TYPE".to_owned(),
            messages_for_rust_laravel::host_key_type().to_owned(),
        ),
        (
            "MESSAGES_PRIMARY_KEY_TYPE".to_owned(),
            messages_for_rust_laravel::primary_key_type().to_owned(),
        ),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    all
}

/// The test application with extra environment.
pub fn configure_with(envs: &[(&str, &str)]) -> ApplicationBuilder {
    testing_for_rust_laravel::app::configure(DIR, MediaLibraryServiceProvider::default().model::<Message>())
        .with_providers(|providers| {
            providers.add(MessagesServiceProvider);
        })
        .with_envs(environment(envs))
        .with_migrations(fixture_migrations())
        .with_services(|app| {
            app.instance_as(Arc::new(PeopleRenderer) as Arc<dyn RenderReference>);
        })
        .refresh_database()
}

pub fn configure() -> ApplicationBuilder {
    configure_with(&[])
}

pub fn create() -> Application {
    configure().create()
}

/// Settings for one test, as env pairs.
pub fn create_with(envs: &[(&str, &str)]) -> Application {
    configure_with(envs).create()
}

/// Swaps a fake in.
pub fn faked(app: &Application) -> Arc<MessagesFake> {
    let fake = Arc::new(MessagesFake::new());
    app.swap_as(Arc::clone(&fake) as Arc<dyn MessagesApi>);
    fake
}

pub fn r<M>(model: &M) -> ModelRef
where
    M: laravel::model::Model,
    M::Key: Into<RefKey>,
{
    ModelRef::of(model)
}

pub async fn person(name: Option<&str>) -> laravel::Result<Person> {
    create!(Person {
        name: name.map(str::to_owned)
    })
    .await
}

pub async fn company() -> laravel::Result<Company> {
    create!(Company {}).await
}

pub async fn login(person: &Person) -> laravel::Result<Login> {
    Login::query()
        .filter(col("id").eq(person.id))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no such person"))
}

pub fn on_sqlite() -> laravel::Result<bool> {
    Ok(laravel::db::default_connection()?.driver() == laravel::db::Driver::Sqlite)
}
