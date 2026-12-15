//! Host model keys and the package's own row keys, each typed at build time (the PHP twin's
//! `messages.key_type` and `messages.primary_key_type`). A reference is normalised before it is
//! stored, compared or authorised: `"5"` and `5` are the same participant, and a key that doesn't
//! spell the built type canonically (`"05"`, `"+5"`, an upper-case UUID, a lower-case ULID) is
//! refused rather than matched loosely.

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::error::MessagesError;

#[cfg(all(feature = "ulid-keys", feature = "uuid-keys"))]
compile_error!("enable one of the `ulid-keys` and `uuid-keys` features, not both");

#[cfg(all(feature = "ulid-ids", feature = "uuid-ids"))]
compile_error!("enable one of the `ulid-ids` and `uuid-ids` features, not both");

/// The key of a sender, participant or context as the `sender_id`, `participant_id` and
/// `context_id` columns store it: an integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys`
/// feature (`MESSAGES_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type HostKey = i64;
/// The key of a sender, participant or context (the `ulid-keys` feature).
#[cfg(feature = "ulid-keys")]
pub type HostKey = laravel::str::Ulid;
/// The key of a sender, participant or context (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type HostKey = laravel::str::Uuid;

/// The key of the package's own rows (threads, messages, participants) and the columns pointing
/// at them: an auto-incrementing integer, or a version 7 UUID / ULID with the `uuid-ids` /
/// `ulid-ids` feature (`MESSAGES_PRIMARY_KEY_TYPE`). Both string keys are time-ordered, so
/// ordering by key stays oldest first.
#[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
pub type MessagingId = i64;
/// The key of the package's own rows (the `ulid-ids` feature).
#[cfg(feature = "ulid-ids")]
pub type MessagingId = laravel::str::Ulid;
/// The key of the package's own rows (the `uuid-ids` feature).
#[cfg(feature = "uuid-ids")]
pub type MessagingId = laravel::str::Uuid;

/// The host key type this build stores (`bigint`, `uuid` or `ulid`): what `MESSAGES_KEY_TYPE`
/// must say.
#[must_use]
pub const fn host_key_type() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The package tables' key type this build stores: what `MESSAGES_PRIMARY_KEY_TYPE` must say.
#[must_use]
pub const fn primary_key_type() -> &'static str {
    if cfg!(feature = "ulid-ids") {
        "ulid"
    } else if cfg!(feature = "uuid-ids") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The host key type in an error message: `integer`, `UUID` or `ULID`.
pub(crate) const fn described() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ULID"
    } else if cfg!(feature = "uuid-keys") {
        "UUID"
    } else {
        "integer"
    }
}

/// `key` as a `T`, only in its canonical spelling.
fn parse<T>(key: &RefKey, bigint: bool) -> Option<T>
where
    T: std::str::FromStr + std::fmt::Display,
{
    if bigint {
        return key.as_int()?.to_string().parse().ok();
    }
    let RefKey::String(text) = key else {
        return None;
    };
    let parsed: T = text.parse().ok()?;
    (parsed.to_string() == *text).then_some(parsed)
}

/// The host key of `model`, in the built type's canonical spelling.
pub(crate) fn key(model: &ModelRef) -> Result<HostKey, MessagesError> {
    parse(&model.id, host_key_type() == "bigint").ok_or_else(|| MessagesError::UnsupportedKey(model.clone()))
}

/// A package row key from text (a command argument, a channel segment), in its canonical
/// spelling only.
pub(crate) fn row_id(text: &str) -> Option<MessagingId> {
    parse(&RefKey::String(text.to_owned()), primary_key_type() == "bigint")
}

/// `model` with its key as the built type spells it.
pub(crate) fn normalise(model: &ModelRef) -> Result<ModelRef, MessagesError> {
    Ok(ModelRef::new(model.kind.clone(), key(model)?))
}

/// Whether two references name the same model (after normalisation; an unusable key matches
/// nothing).
pub(crate) fn same(first: &ModelRef, second: &ModelRef) -> bool {
    first.kind == second.kind && matches!((key(first), key(second)), (Ok(a), Ok(b)) if a == b)
}

/// A reference from stored columns.
pub(crate) fn stored(kind: Option<&String>, id: Option<HostKey>) -> Option<ModelRef> {
    match (kind, id) {
        (Some(kind), Some(id)) if !kind.is_empty() => Some(ModelRef::new(kind.clone(), id)),
        _ => None,
    }
}

/// A random host key of the built type, for the factories.
pub(crate) fn fake_host_key(fake: &mut laravel::model::Faker) -> HostKey {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        fake.number(1_i64..=1_000_000)
    }
    #[cfg(feature = "ulid-keys")]
    {
        fake.ulid()
    }
    #[cfg(feature = "uuid-keys")]
    {
        fake.uuid()
    }
}

/// The class basename of a morph name: the part after the last `\` (the PHP `class_basename`),
/// so a morph name that is a class path never reaches the wire whole.
pub(crate) fn basename(kind: &str) -> &str {
    kind.rsplit('\\').next().unwrap_or(kind)
}

/// `reference` rendered under `role` by the host's renderer. A renderer that answers the
/// reference's own `type` (the toolkit's default does) gets its basename instead: a host without
/// a morph map stores `App\\Models\\User`, and the wire never carries a class name (PHP sends
/// `class_basename`). A host renderer's own `type` is kept.
pub(crate) async fn render(role: &str, reference: &ModelRef) -> Result<serde_json::Value, MessagesError> {
    let mut value = package_toolkit_for_rust_laravel::reference::render_one(role, reference).await?;
    if let Some(object) = value.as_object_mut()
        && object.get("type").and_then(serde_json::Value::as_str) == Some(reference.kind.as_str())
    {
        object.insert("type".to_owned(), serde_json::Value::from(basename(&reference.kind)));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    #[test]
    fn canonical_digit_strings_are_their_integer() {
        assert_eq!(key(&ModelRef::new("user", "5")).ok(), Some(5));
        assert!(key(&ModelRef::new("user", "05")).is_err());
        assert!(key(&ModelRef::new("user", " 5")).is_err());
        assert_eq!(key(&ModelRef::new("user", 7)).ok(), Some(7));
        assert!(key(&ModelRef::new("user", "+5")).is_err());
        assert!(key(&ModelRef::new("user", "")).is_err());
        assert!(key(&ModelRef::new("user", "5a")).is_err());
        assert!(key(&ModelRef::new("user", "99999999999999999999")).is_err());
    }

    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    #[test]
    fn same_compares_normalised_keys() {
        assert!(same(&ModelRef::new("user", "5"), &ModelRef::new("user", 5)));
        assert!(!same(&ModelRef::new("user", "05"), &ModelRef::new("user", 5)));
        assert!(!same(&ModelRef::new("user", 5), &ModelRef::new("team", 5)));
        assert!(!same(&ModelRef::new("user", "x"), &ModelRef::new("user", "x")));
    }

    #[test]
    fn basenames_drop_namespaces() {
        assert_eq!(basename("App\\Models\\User"), "User");
        assert_eq!(basename("user"), "user");
        #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
        let id: HostKey = 7;
        #[cfg(feature = "ulid-keys")]
        let id = laravel::str::Ulid::from(7_u128);
        #[cfg(feature = "uuid-keys")]
        let id = laravel::str::Uuid::from_u128(7);
        assert!(stored(Some(&String::new()), Some(id)).is_none());
        assert!(stored(None, Some(id)).is_none());
        assert_eq!(
            stored(Some(&"user".to_owned()), Some(id)),
            Some(ModelRef::new("user", id))
        );
    }

    #[test]
    fn uuids_are_read_lowercase_and_ulids_uppercase() {
        let lower = "0193b6a2-6f1e-7c3a-9d2b-4c5e6f708192";
        let read = parse::<laravel::str::Uuid>(&RefKey::String(lower.into()), false);
        assert_eq!(read.map(|id| id.to_string()).as_deref(), Some(lower));
        assert!(parse::<laravel::str::Uuid>(&RefKey::String(lower.to_uppercase()), false).is_none());
        assert!(parse::<laravel::str::Uuid>(&RefKey::Int(5), false).is_none());
        let upper = "01HZY3M5Q8V2N4K6R9T0W1X2Y3";
        let read = parse::<laravel::str::Ulid>(&RefKey::String(upper.into()), false);
        assert_eq!(read.map(|id| id.to_string()).as_deref(), Some(upper));
        assert!(parse::<laravel::str::Ulid>(&RefKey::String(upper.to_lowercase()), false).is_none());
        assert_eq!(key(&ModelRef::new("user", 5)).is_ok(), host_key_type() == "bigint");
        assert_eq!(row_id("5").is_some(), primary_key_type() == "bigint");
    }
}
