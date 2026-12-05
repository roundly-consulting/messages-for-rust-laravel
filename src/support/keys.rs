//! Host model keys. The messaging columns hold integer keys, so a reference is normalised before
//! it is stored, compared or authorised: `"05"` and `5` are the same participant, and a key that
//! spells no integer is refused rather than matched loosely.

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::error::MessagesError;

/// The integer key of `model`: an integer key, or a string of digits only.
pub(crate) fn key(model: &ModelRef) -> Result<i64, MessagesError> {
    match &model.id {
        RefKey::Int(id) => Ok(*id),
        RefKey::String(id) if !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) => {
            id.parse().map_err(|_| MessagesError::UnsupportedKey(model.clone()))
        }
        RefKey::String(_) => Err(MessagesError::UnsupportedKey(model.clone())),
    }
}

/// `model` with its key as the integer it spells.
pub(crate) fn normalise(model: &ModelRef) -> Result<ModelRef, MessagesError> {
    Ok(ModelRef::new(model.kind.clone(), RefKey::Int(key(model)?)))
}

/// Whether two references name the same model (after normalisation; an unusable key matches
/// nothing).
pub(crate) fn same(first: &ModelRef, second: &ModelRef) -> bool {
    first.kind == second.kind && matches!((key(first), key(second)), (Ok(a), Ok(b)) if a == b)
}

/// A reference from stored columns.
pub(crate) fn stored(kind: Option<&String>, id: Option<i64>) -> Option<ModelRef> {
    match (kind, id) {
        (Some(kind), Some(id)) if !kind.is_empty() => Some(ModelRef::new(kind.clone(), RefKey::Int(id))),
        _ => None,
    }
}

/// The class basename of a morph name: the part after the last `\` (the PHP `class_basename`),
/// so a morph name that is a class path never reaches the wire whole.
pub(crate) fn basename(kind: &str) -> &str {
    kind.rsplit('\\').next().unwrap_or(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digit_strings_are_their_integer() {
        assert_eq!(key(&ModelRef::new("user", "05")).ok(), Some(5));
        assert_eq!(key(&ModelRef::new("user", 7)).ok(), Some(7));
        assert!(key(&ModelRef::new("user", "+5")).is_err());
        assert!(key(&ModelRef::new("user", "")).is_err());
        assert!(key(&ModelRef::new("user", "5a")).is_err());
        assert!(key(&ModelRef::new("user", "99999999999999999999")).is_err());
    }

    #[test]
    fn same_compares_normalised_keys() {
        assert!(same(&ModelRef::new("user", "05"), &ModelRef::new("user", 5)));
        assert!(!same(&ModelRef::new("user", 5), &ModelRef::new("team", 5)));
        assert!(!same(&ModelRef::new("user", "x"), &ModelRef::new("user", "x")));
    }

    #[test]
    fn basenames_drop_namespaces() {
        assert_eq!(basename("App\\Models\\User"), "User");
        assert_eq!(basename("user"), "user");
        assert!(stored(Some(&String::new()), Some(1)).is_none());
        assert!(stored(None, Some(1)).is_none());
    }
}
