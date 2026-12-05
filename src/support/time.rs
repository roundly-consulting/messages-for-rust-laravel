//! The PHP twin's date formats.

use laravel::time::Timestamp;

/// Carbon's `toIso8601String()` in UTC: `2026-01-02T03:04:05+00:00`.
pub(crate) fn iso(moment: Timestamp) -> String {
    moment.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}

/// Carbon's `toDateTimeString()` in UTC: `2026-01-02 03:04:05`.
pub(crate) fn date_time(moment: Timestamp) -> String {
    moment.strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// The current moment, as the package stamps it.
pub(crate) fn now() -> Timestamp {
    laravel::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_match_carbon() {
        let moment: Timestamp = "2026-01-02T03:04:05Z".parse().unwrap_or(Timestamp::UNIX_EPOCH);
        assert_eq!(iso(moment), "2026-01-02T03:04:05+00:00");
        assert_eq!(date_time(moment), "2026-01-02 03:04:05");
    }
}
