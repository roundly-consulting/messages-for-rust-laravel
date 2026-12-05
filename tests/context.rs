//! The thread context: a resolver limits every read and write to the current context (the PHP
//! `ThreadContextTest` and `ThreadContextScopeTest`).

mod common;

use std::sync::Arc;

use laravel::testing::prelude::*;
use messages_for_rust_laravel::data::Listing;
use messages_for_rust_laravel::{
    MessagesError, ModelRef, ResolvesThreadContext, Thread, messages, without_context_scope,
};
use package_toolkit_for_rust_laravel::async_trait;

use common::r;

struct Fixed(ModelRef);

#[async_trait]
impl ResolvesThreadContext for Fixed {
    async fn current_context(&self) -> laravel::Result<Option<ModelRef>> {
        Ok(Some(self.0.clone()))
    }
}

struct Failing;

#[async_trait]
impl ResolvesThreadContext for Failing {
    async fn current_context(&self) -> laravel::Result<Option<ModelRef>> {
        Err(laravel::Error::msg("no tenant"))
    }
}

async fn setup() -> laravel::Result<(ModelRef, ModelRef, ModelRef, ModelRef, Thread, Thread)> {
    let ada = r(&common::person(Some("Ada")).await?);
    let bob = r(&common::person(Some("Bob")).await?);
    let acme = r(&common::company().await?);
    let globex = r(&common::company().await?);
    let in_acme = messages()
        .start("Acme")
        .for_context(acme.clone())
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    let in_globex = messages()
        .start("Globex")
        .for_context(globex.clone())
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    Ok((ada, bob, acme, globex, in_acme, in_globex))
}

#[laravel::test(app = common::create)]
async fn a_resolver_limits_reads_and_writes(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob, acme, globex, in_acme, in_globex) = setup().await?;
    messages().send(&in_acme, Some(&ada), "a").await?;
    messages().send(&in_globex, Some(&ada), "g").await?;

    messages()
        .resolve_context_using(Some(Arc::new(Fixed(acme.clone())) as Arc<dyn ResolvesThreadContext>))
        .await?;
    assert_eq!(messages().current_context().await?, Some(acme.clone()));

    let inbox = messages().inbox_for(&bob, Listing::default()).await?;
    assert_eq!(
        inbox.items().iter().map(|thread| thread.id).collect::<Vec<_>>(),
        vec![in_acme.id]
    );
    assert_eq!(messages().unread_count(&bob, None, None).await?, 1);

    let outside = messages().send(&in_globex, Some(&ada), "nope").await;
    assert!(
        matches!(outside, Err(MessagesError::OutsideCurrentContext(_))),
        "{outside:?}"
    );
    let read = messages().mark_read(&in_globex, &bob).await;
    assert!(matches!(read, Err(MessagesError::OutsideCurrentContext(_))), "{read:?}");
    let mismatch = messages()
        .start("Other")
        .for_context(globex.clone())
        .with_participants([ada.clone()])
        .create()
        .await;
    assert!(matches!(mismatch, Err(MessagesError::ContextMismatch)), "{mismatch:?}");

    // A new thread lands in the current context, and a direct thread too.
    let started = messages()
        .start("Here")
        .with_participants([ada.clone()])
        .create()
        .await?;
    assert_eq!(started.context(), Some(acme.clone()));
    let direct = messages().direct(&ada, &bob, None).await?;
    assert_eq!(direct.context(), Some(acme.clone()));

    // The scope can be lifted for trusted work.
    let everywhere = without_context_scope(async { messages().unread_count(&bob, None, None).await }).await?;
    assert_eq!(everywhere, 2);
    let lifted = messages()
        .without_context_scope(async { messages().inbox_for(&bob, Listing::default()).await })
        .await?;
    assert_eq!(lifted.items().len(), 3);

    messages().resolve_context_using(None).await?;
    assert_eq!(messages().current_context().await?, None);
    assert_eq!(messages().unread_count(&bob, None, None).await?, 2);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_closure_is_a_resolver(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (_, bob, _, globex, _, in_globex) = setup().await?;
    let tenant = globex.clone();
    let resolver = move || Some(tenant.clone());
    messages()
        .resolve_context_using(Some(Arc::new(resolver) as Arc<dyn ResolvesThreadContext>))
        .await?;
    let inbox = messages().inbox_for(&bob, Listing::default()).await?;
    assert_eq!(
        inbox.items().iter().map(|thread| thread.id).collect::<Vec<_>>(),
        vec![in_globex.id]
    );
    Ok(())
}

fn with_container_resolver() -> Application {
    common::configure()
        .with_services(|app| {
            app.instance_as(Arc::new(Failing) as Arc<dyn ResolvesThreadContext>);
        })
        .create()
}

#[laravel::test(app = with_container_resolver)]
async fn a_failing_resolver_stops_the_call(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let result = messages().current_context().await;
    assert!(result.is_err(), "{result:?}");
    let ada = r(&common::person(Some("Ada")).await?);
    let started = messages().start("x").with_participants([ada]).create().await;
    assert!(started.is_err(), "{started:?}");
    Ok(())
}
