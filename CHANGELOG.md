# Changelog

All notable changes to `messages-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added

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
