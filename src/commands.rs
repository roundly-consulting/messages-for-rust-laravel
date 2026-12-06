//! The `messages:*` console commands, with the PHP twin's names, options and messages.

use laravel::console::{Console, command};

use crate::config::MessagesConfig;
use crate::helper::api;
use crate::models::Thread;
use crate::support::context;

/// PHP's `FILTER_VALIDATE_INT` with a minimum of 1: surrounding whitespace and a `+` allowed, no
/// leading zero, no fraction.
fn days(value: &str) -> Option<i64> {
    let value = value.trim();
    let digits = value.strip_prefix('+').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) || digits.starts_with('0') {
        return None;
    }
    digits.parse().ok().filter(|days| *days >= 1)
}

/// Permanently delete messages older than the retention window.
#[command("messages:prune")]
pub async fn prune(
    /// Delete messages older than this many days.
    #[arg(long, allow_hyphen_values = true)]
    days: Option<String>,
    /// Limit pruning to a single thread id.
    #[arg(long, allow_hyphen_values = true)]
    thread: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let window = match days.as_deref() {
        None => i64::try_from(MessagesConfig::current().prune_days()).unwrap_or(i64::MAX),
        Some(given) => {
            let Some(window) = self::days(given) else {
                console.error(format!(
                    "The --days option must be a whole number of at least 1, [{given}] given."
                ));
                return Ok(1);
            };
            window
        }
    };
    let mut only = None;
    if let Some(id) = thread.as_deref().filter(|id| !id.is_empty()) {
        // With the trashed ones: a trashed thread's messages are still prunable. An id that names
        // no thread is refused: no thread would prune every thread.
        let found = match package_toolkit_for_rust_laravel::reference::parse_int_key(id) {
            Some(key) => {
                Thread::query()
                    .filter(laravel::db::col("messaging_threads.id").eq(key))
                    .filter(context::scope().await?)
                    .first()
                    .await?
            }
            None => None,
        };
        let Some(found) = found else {
            console.error(format!("No thread with id [{id}] exists."));
            return Ok(1);
        };
        only = Some(found);
    }
    let deleted = api().await?.prune(Some(window), only.as_ref()).await?;
    console.line(format!("Pruned {deleted} message(s) older than {window} day(s)."));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::days;

    #[test]
    fn days_follow_php_filter_validate_int() {
        assert_eq!(days("5"), Some(5));
        assert_eq!(days(" 5 "), Some(5));
        assert_eq!(days("+5"), Some(5));
        for refused in ["05", "0", "-1", "1.0", "1e2", "00", "", "ten"] {
            assert_eq!(days(refused), None, "{refused}");
        }
    }
}
