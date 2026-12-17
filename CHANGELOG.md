# Changelog

All notable changes to `messages-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`), with `package-toolkit-for-rust-laravel`,
  `enums-for-rust-laravel` and `media-library-for-rust-laravel` 0.2.
- **Breaking:** with `ulid-keys` / `ulid-ids`, `HostKey` / `MessagingId` are `laravel::str::Ulid` (the
  toolkit's `LowerUlid` is gone). Keys still bind, store and print lower case, as PHP's `HasUlids`
  writes them, and a key that isn't spelled lower case (upper or mixed case) is still `UnsupportedKey`.
- Attachments added in a host transaction that rolls back are now deleted (media-library 0.2).

## 0.1.0 - 2026-12-16

### Added

- UUID and ULID keys, the PHP twin's two key-type settings as features: `uuid-keys` / `ulid-keys`
  (senders, participants, contexts; `HostKey`) and `uuid-ids` / `ulid-ids` (threads, messages,
  participants; `MessagingId`). Each `MESSAGES_*KEY_TYPE` must name the built type; a host key of
  another type or spelling is `UnsupportedKey`.
- `ModelRef`, `RefKey`, `RenderReference`, `async_trait` and the enum `Helpers` re-exported at the
  crate root.
- Direct, group and public threads between any host models, with an optional thread context
  (a team or a project) and a stable direct-thread key per pair.
- Messages: send, reply with a quote, edit, unsend and restore; system notices; previews.
- Read receipts, unread counts per thread, per context and overall, and the inbox listing.
- Participant roles (owner, admin, member), adding, removing, leaving, role changes and
  ownership transfer, with the PHP twin's permission rules.
- Attachments through media-library, with temporary URLs and variant warming.
- Realtime broadcasts (per-participant or per-thread channels, typing signals) and the channel
  authorization helper `register_channels`.
- New-message notifications through a host `NotifiesParticipants` service.
- `laravel messages:prune`, the `HasMessaging` trait, JSON resources, `MessagesFake`, and en/sk
  translations.

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- With `ulid-keys` / `ulid-ids`, `HostKey` / `MessagingId` are the toolkit's `LowerUlid`: ULIDs are
  bound, stored and read lower case, as PHP's `HasUlids` writes them, so rows the PHP twin wrote
  match on PostgreSQL and SQLite; an upper-case ULID is `UnsupportedKey` (breaking).
- `register_channels::<User>(config)` takes the routes' configuration and returns the closure for
  `routing.channels`, so custom channel names get their authorizers (breaking).

### Fixed

- On SQLite, `prune` returns the messages it deleted: Laravel Rust 0.3 counts the foreign-key
  actions (a reply's `parent_message_id` set to null) as affected rows too.
- `api()` and `messages()` return an error outside an application instead of panicking.
- A string participant key must spell its integer canonically: `"05"`, `"+5"` and `" 5"` are
  `UnsupportedKey`, and `messages:prune --thread=05` names no thread.
- The ownership errors no longer name a PHP method (lang lines synced from the PHP twin).
- A broadcast, notification or host listener failing after a write committed is reported instead of
  failing the call, so a retry can't store a message twice; `MessageSent` and `ThreadCreated` still
  fire.
- Custom `MESSAGES_BROADCASTING_*_CHANNEL` names are authorized (they were refused with 403).
- `messages:prune` reads keys a page at a time instead of loading every prunable message.
- A host listener failing on a package event dispatched after the write (`MessageSent`,
  `ThreadCreated`, `MessageEdited`, `MessageDeleted`, `ParticipantJoined`, `ParticipantLeft`,
  `ThreadRead`, `ThreadRenamed`, `ThreadArchived`) is reported and the stored result returned, so
  a retry cannot store the write twice.
- With `MESSAGES_SYSTEM_MESSAGES` on, a failing system notice (a host renderer that is down) after
  a join, removal or rename is reported and the stored change returned, instead of failing a call
  whose retry would skip the notice.
- Host references rendered by the default renderer carry the morph name's basename (`User`, never
  `App\\Models\\User`) in resources, broadcasts and system-notice meta, like PHP's
  `class_basename` (the toolkit's `reference::class_basename`, so `/` separates too); a host renderer's
  own `type` is kept.
- `Thread::latest_message()` and `latest_message_preview()` read the stored pointer, so a thread
  held before a send sees the new message.
- On MySQL and MariaDB the newest-message lookup under the thread lock reads with a shared lock,
  so a REPEATABLE READ snapshot cannot point the thread at an unsent message.
- A role change reads, checks and writes under the thread lock, so a racing ownership transfer
  cannot leave the thread without an owner.
