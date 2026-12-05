//! Writes whose after-commit work may fail: a broadcast, a notification, a host listener.

use std::sync::{Arc, Mutex, PoisonError};

use laravel::db::{self, AfterCommitError};

use crate::error::{MessagesError, framework};

/// Runs `work` in a transaction and returns its value.
///
/// When the commit succeeded but held after-commit work failed (a host listener on a package
/// model, say), the write is stored: the failure is reported and the committed value returned,
/// so a caller never retries a write that already happened. The PHP twin queues that work, so
/// it never fails the call either.
pub(crate) async fn transaction<T, F>(work: F) -> Result<T, MessagesError>
where
    T: Clone + Send + 'static,
    F: AsyncFnOnce() -> Result<T, MessagesError>,
{
    let slot: Arc<Mutex<Option<T>>> = Arc::default();
    let kept = Arc::clone(&slot);
    let result = db::transaction(async move |_tx| {
        let value = work().await.map_err(framework)?;
        *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(value.clone());
        Ok(value)
    })
    .await;
    match result {
        Ok(value) => Ok(value),
        Err(error) if error.is::<AfterCommitError>() => {
            let committed = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
            match committed {
                Some(value) => {
                    laravel::report(error);
                    Ok(value)
                }
                None => Err(MessagesError::lift(error)),
            }
        }
        Err(error) => Err(MessagesError::lift(error)),
    }
}

/// Reports a failure of work that runs after a write committed, and carries on.
pub(crate) fn reported(result: Result<(), MessagesError>) {
    if let Err(error) = result {
        laravel::report(error);
    }
}
