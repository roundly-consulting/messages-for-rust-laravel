<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/messages-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=messages-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/messages-for-rust-laravel/main/art/hero.png" alt="Messages for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/messages-for-rust-laravel"><img src="https://img.shields.io/crates/v/messages-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/messages-for-rust-laravel"><img src="https://img.shields.io/docsrs/messages-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/messages-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/messages-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/messages-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/messages-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=messages-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Messages for Rust Laravel

Conversations for Laravel Rust: direct and group threads between any of your models, read receipts
and unread counts, replies, edits and unsends, roles, attachments through media-library, and
realtime broadcasts with no class names on the wire.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add messages-for-rust-laravel
cargo add media-library-for-rust-laravel   # its provider stores the attachments
```

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql` or
`database-sqlite`) completes the build. `ModelRef`, `RefKey`, `RenderReference`, `async_trait` and the enum `Helpers` are
re-exported at the crate root, so the toolkit isn't needed for them.

## Usage

Register media-library (it stores attachments) and this provider, then talk through the helper:

```rust
use media_library_for_rust_laravel::MediaLibraryServiceProvider;
use messages_for_rust_laravel::{Message, MessagesServiceProvider, messages};
use messages_for_rust_laravel::ModelRef;

Application::configure().with_providers(|providers| {
    providers.add(MediaLibraryServiceProvider::default().model::<Message>());
    providers.add(MessagesServiceProvider);
});

let (ada, bob) = (ModelRef::of(&ada), ModelRef::of(&bob));

// A group thread Ada owns, and a message in it.
let crew = messages().start("Crew").with_participants([ada.clone(), bob.clone()]).create().await?;
messages().send(&crew, Some(&ada), "Hello crew!").await?;

// The direct thread between them (the same one, whoever asks).
let direct = messages().direct(&bob, &ada, None).await?;
messages().to(&direct).from(bob.clone()).send("ping").await?;

assert_eq!(messages().unread_count(&bob, Some(&crew), None).await?, 1);
messages().mark_read(&crew, &bob).await?;
assert_eq!(messages().unread_count(&bob, None, None).await?, 0);
```

Host models can also implement `HasMessaging` (`ada.send_message_to(&crew, "Hi")`), and tests swap
in `MessagesFake` to assert what was sent.

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/messages-for-rust-laravel](https://roundly-consulting.com/open-source/docs/messages-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=messages-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=messages-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=messages-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
