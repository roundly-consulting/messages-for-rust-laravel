use laravel::db::{self, col, values};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::StartThread;
use crate::data::NewThread;
use crate::error::MessagesError;
use crate::models::Thread;
use crate::support::{context, keys};

const ATTEMPTS: u32 = 3;

/// The direct thread between two models, started when there is none (the PHP
/// `FindOrCreateDirectThread`). A race on the pair key is retried; a key held by a thread that
/// no longer is that pair's (someone left) is released first.
#[derive(Debug, Clone, Copy, Default)]
pub struct FindOrCreateDirectThread {
    start: StartThread,
}

impl FindOrCreateDirectThread {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            start: StartThread::new(),
        }
    }

    /// The thread of `first` and `second` (in `context`), and whether it was started now.
    ///
    /// # Errors
    ///
    /// [`MessagesError::ContextMismatch`], or a database error (the unique violation once the
    /// attempts run out).
    pub async fn execute(
        &self,
        first: &ModelRef,
        second: &ModelRef,
        in_context: Option<&ModelRef>,
    ) -> Result<(Thread, bool), MessagesError> {
        let first = keys::normalise(first)?;
        let second = keys::normalise(second)?;
        let in_context = context::for_new_thread(in_context).await?;
        let key = Thread::direct_key_for(&first, &second, in_context.as_ref())?;
        let mut attempt = 1;
        loop {
            if let Some(existing) = between(&first, &second, in_context.as_ref()).await? {
                return Ok((existing, false));
            }
            let mut thread = NewThread::direct(first.clone(), second.clone());
            thread.direct_key = Some(key.clone());
            thread.context = in_context.clone();
            match Box::pin(self.start.execute(thread)).await {
                Ok(thread) => return Ok((thread, true)),
                Err(error) if error.is_unique_violation() && attempt < ATTEMPTS => {
                    attempt += 1;
                    release_stale_key(&key, &first, &second, in_context.as_ref()).await?;
                }
                Err(error) => return Err(error),
            }
        }
    }
}

fn pair(
    first: &ModelRef,
    second: &ModelRef,
    in_context: Option<&ModelRef>,
) -> Result<laravel::db::Condition, MessagesError> {
    let scope = match in_context {
        Some(in_context) => Thread::for_context(in_context)?,
        None => Thread::without_context(),
    };
    Ok(Thread::between(first, second)? & scope)
}

async fn between(
    first: &ModelRef,
    second: &ModelRef,
    in_context: Option<&ModelRef>,
) -> Result<Option<Thread>, MessagesError> {
    Ok(Thread::query()
        .filter(Thread::kept())
        .filter(context::scope().await?)
        .filter(pair(first, second, in_context)?)
        .order_by(Thread::id)
        .first()
        .await?)
}

async fn release_stale_key(
    key: &str,
    first: &ModelRef,
    second: &ModelRef,
    in_context: Option<&ModelRef>,
) -> Result<(), MessagesError> {
    let holder = Thread::query()
        .filter(context::scope().await?)
        .filter(Thread::direct_key.eq(Some(key.to_owned())))
        .value(Thread::id)
        .await?;
    let Some(holder) = holder else {
        return Ok(());
    };
    let still_the_pair = Thread::query()
        .filter(Thread::kept())
        .filter(context::scope().await?)
        .filter(pair(first, second, in_context)?)
        .filter(col("messaging_threads.id").eq(holder))
        .exists()
        .await?;
    if still_the_pair {
        return Ok(());
    }
    db::table("messaging_threads")
        .filter(col("id").eq(holder))
        .filter(col("direct_key").eq(key.to_owned()))
        .update(values! { direct_key: None::<String> })
        .await?;
    Ok(())
}
