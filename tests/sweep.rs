//! Fleet sweep pins: no panic outside an application; the prune command takes canonical ids only.

mod common;

use laravel::testing::prelude::*;
use messages_for_rust_laravel::{MessagesError, api, messages};
use package_toolkit_for_rust_laravel::app::NoApplication;

#[tokio::test]
async fn the_api_is_an_error_outside_an_application() {
    let error = api().await.err().unwrap_or_else(|| panic!("resolved"));
    let MessagesError::Framework(error) = error else {
        panic!("{error:?}");
    };
    assert!(error.downcast_ref::<NoApplication>().is_some());
}

#[laravel::test(app = common::create)]
async fn prune_refuses_a_non_canonical_thread_id(app: Application) -> laravel::Result<()> {
    let ada = common::r(&common::person(Some("Ada")).await?);
    let crew = messages().start("Crew").with_participants([ada]).create().await?;
    app.command(&format!("messages:prune --thread=0{}", crew.id))
        .await
        .assert_exit_code(1);
    app.command(&format!("messages:prune --thread={}", crew.id))
        .await
        .assert_successful();
    Ok(())
}
