//! Broadcast channel names (the PHP `BroadcastChannels`).

use sha2::{Digest, Sha256};

use crate::config::MessagesConfig;

/// A participant's own channel: the per-participant template with `{name}` (the lowercased
/// basename), `{alias}` (the morph name when channel-safe, else a hash of it), `{type}` (`\` as
/// `.`, lowercased) and `{id}` filled.
pub(crate) fn participant(kind: &str, id: &str) -> String {
    MessagesConfig::current()
        .thread_per_participant_channel()
        .replace("{name}", &crate::support::keys::basename(kind).to_lowercase())
        .replace("{alias}", &alias(kind))
        .replace("{type}", &kind.replace('\\', ".").to_lowercase())
        .replace("{id}", id)
}

/// The morph name when it is channel-safe, else the first 16 hex digits of its SHA-256, so a
/// class path never shows up in a channel name.
pub(crate) fn alias(kind: &str) -> String {
    let safe = !kind.is_empty()
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'=' | b'@' | b',' | b';'));
    if safe {
        return kind.to_owned();
    }
    hex::encode(Sha256::digest(kind.as_bytes()))[..16].to_owned()
}

/// The thread's channel templates, without duplicates: messages first, then participants.
pub(crate) fn thread_templates(config: &MessagesConfig) -> Vec<String> {
    let mut templates = vec![config.messages_channel().to_owned()];
    let participants = config.participants_channel().to_owned();
    if !templates.contains(&participants) {
        templates.push(participants);
    }
    templates
}

/// The thread's channels, without duplicates.
pub(crate) fn thread(id: crate::MessagingId) -> Vec<String> {
    let mut channels: Vec<String> = Vec::new();
    for template in thread_templates(&MessagesConfig::current()) {
        let channel = template.replace("{id}", &id.to_string());
        if !channels.contains(&channel) {
            channels.push(channel);
        }
    }
    channels
}

/// The `{placeholders}` of a template, in order.
pub(crate) fn placeholders(template: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else { break };
        found.push(after[..end].to_owned());
        rest = &after[end + 1..];
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_hide_unsafe_names() {
        assert_eq!(alias("ContractPerson"), "ContractPerson");
        assert_eq!(alias("App\\Models\\User"), "d59a159d1113876f");
    }

    #[test]
    fn placeholders_are_found_in_order() {
        assert_eq!(placeholders("a.{name}.{id}"), vec!["name".to_owned(), "id".to_owned()]);
        assert_eq!(placeholders("plain"), Vec::<String>::new());
        assert_eq!(placeholders("a.{open"), Vec::<String>::new());
    }
}
