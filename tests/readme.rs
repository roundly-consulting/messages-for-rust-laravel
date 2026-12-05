//! The README's usage example, run as written.

mod common;

use laravel::testing::prelude::*;
use messages_for_rust_laravel::messages;
use package_toolkit_for_rust_laravel::reference::ModelRef;

#[laravel::test(app = common::create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::person(Some("Ada")).await?;
    let bob = common::person(Some("Bob")).await?;

    // README:start
    let (ada, bob) = (ModelRef::of(&ada), ModelRef::of(&bob));

    // A group thread Ada owns, and a message in it.
    let crew = messages()
        .start("Crew")
        .with_participants([ada.clone(), bob.clone()])
        .create()
        .await?;
    messages().send(&crew, Some(&ada), "Hello crew!").await?;

    // The direct thread between them (the same one, whoever asks).
    let direct = messages().direct(&bob, &ada, None).await?;
    messages().to(&direct).from(bob.clone()).send("ping").await?;

    assert_eq!(messages().unread_count(&bob, Some(&crew), None).await?, 1);
    messages().mark_read(&crew, &bob).await?;
    assert_eq!(messages().unread_count(&bob, None, None).await?, 0);
    // README:end

    assert_eq!(messages().direct(&ada, &bob, None).await?.id, direct.id);
    Ok(())
}
