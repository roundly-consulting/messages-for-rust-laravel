//! The fail-closed thread context hook (the PHP `ThreadContext` + `ThreadContextScope`).
//!
//! While a resolver returns a context, every thread the package reads is limited to exactly that
//! context, and a thread of another context (or of none) handed to the API is refused.

use std::sync::{Arc, RwLock};

use laravel::db::{self, Condition, col};
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::MessagesError;
use crate::models::Thread;
use crate::support::keys;

/// Resolves the current thread context: the company, project or order every thread read is
/// limited to while it answers `Some` (the PHP `ResolvesThreadContext`).
///
/// Register one in the container (`app.instance_as(Arc::new(CurrentCompany) as Arc<dyn
/// ResolvesThreadContext>)`), or set one at runtime with
/// [`MessagesApi::resolve_context_using`](crate::MessagesApi::resolve_context_using), which
/// takes precedence. A plain `Fn() -> Option<ModelRef>` is a resolver too.
#[async_trait]
pub trait ResolvesThreadContext: Send + Sync {
    /// The current context, or `None` for no limit.
    async fn current_context(&self) -> laravel::Result<Option<ModelRef>>;
}

#[async_trait]
impl<F> ResolvesThreadContext for F
where
    F: Fn() -> Option<ModelRef> + Send + Sync,
{
    async fn current_context(&self) -> laravel::Result<Option<ModelRef>> {
        Ok(self())
    }
}

/// The resolver set at runtime (the PHP `Messages::resolveContextUsing()`), one per application.
#[derive(Default)]
pub struct ThreadContext {
    resolver: RwLock<Option<Arc<dyn ResolvesThreadContext>>>,
}

impl std::fmt::Debug for ThreadContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let set = self.resolver.read().is_ok_and(|resolver| resolver.is_some());
        formatter.debug_struct("ThreadContext").field("resolver", &set).finish()
    }
}

impl ThreadContext {
    pub(crate) fn set(&self, resolver: Option<Arc<dyn ResolvesThreadContext>>) {
        if let Ok(mut slot) = self.resolver.write() {
            *slot = resolver;
        }
    }

    fn get(&self) -> Option<Arc<dyn ResolvesThreadContext>> {
        self.resolver.read().ok().and_then(|resolver| resolver.clone())
    }
}

tokio::task_local! {
    // Set while `without_context_scope` runs: task-local, so it never reaches another request or
    // a job the work dispatches.
    static SUSPENDED: ();
}

/// Runs `work` with the context limit off (the PHP `withoutContextScope`): an admin screen or a
/// job that must see every thread. The suspension covers this task only.
pub async fn without_context_scope<F: Future>(work: F) -> F::Output {
    SUSPENDED.scope((), work).await
}

async fn resolver() -> Option<Arc<dyn ResolvesThreadContext>> {
    if let Ok(context) = package_toolkit_for_rust_laravel::app::resolve::<ThreadContext>().await
        && let Some(resolver) = context.get()
    {
        return Some(resolver);
    }
    package_toolkit_for_rust_laravel::app::resolve::<dyn ResolvesThreadContext>()
        .await
        .ok()
        .map(Arc::from)
}

/// The current context, with its key normalised; `None` while suspended or without a resolver.
pub(crate) async fn current() -> Result<Option<ModelRef>, MessagesError> {
    if SUSPENDED.try_with(|()| ()).is_ok() {
        return Ok(None);
    }
    let Some(resolver) = resolver().await else {
        return Ok(None);
    };
    match resolver.current_context().await? {
        Some(context) => Ok(Some(keys::normalise(&context)?)),
        None => Ok(None),
    }
}

/// Threads in `context` (the PHP `forContext` scope).
pub(crate) fn in_context(context: &ModelRef) -> Result<Condition, MessagesError> {
    let id = keys::key(context)?;
    Ok(col("messaging_threads.context_type").eq(context.kind.clone()) & col("messaging_threads.context_id").eq(id))
}

/// The current context's limit on `messaging_threads`: matches every thread without one.
pub(crate) async fn scope() -> Result<Condition, MessagesError> {
    match current().await? {
        Some(context) => in_context(&context),
        None => Ok(db::all(Vec::<Condition>::new())),
    }
}

/// The context a new thread gets: the requested one (which must be the current one, when there
/// is one), else the current one (the PHP `forNewThread`).
pub(crate) async fn for_new_thread(requested: Option<&ModelRef>) -> Result<Option<ModelRef>, MessagesError> {
    let current = current().await?;
    let Some(requested) = requested else {
        return Ok(current);
    };
    let requested = keys::normalise(requested)?;
    if let Some(current) = &current
        && current != &requested
    {
        return Err(MessagesError::ContextMismatch);
    }
    Ok(Some(requested))
}

/// Refuses a thread outside the current context.
pub(crate) async fn guard(thread: &Thread) -> Result<(), MessagesError> {
    if let Some(current) = current().await?
        && !thread.is_in_context(Some(&current))
    {
        return Err(MessagesError::OutsideCurrentContext(thread.id));
    }
    Ok(())
}

/// Refuses a thread key outside the current context (a trashed thread still counts).
pub(crate) async fn guard_thread_id(thread_id: crate::MessagingId) -> Result<(), MessagesError> {
    if let Some(current) = current().await? {
        let found = Thread::query()
            .filter(col("messaging_threads.id").eq(thread_id))
            .filter(in_context(&current)?)
            .exists()
            .await?;
        if !found {
            return Err(MessagesError::OutsideCurrentContext(thread_id));
        }
    }
    Ok(())
}
