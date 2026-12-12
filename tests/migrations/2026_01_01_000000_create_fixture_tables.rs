use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("people", |table| {
            #[cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
            table.id();
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
            table.string("name").nullable();
            table.string("password").default("");
            table.string("remember_token").nullable();
        })
        .await?;
    tx.schema()
        .create("companies", |table| {
            #[cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
            table.id();
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
        })
        .await
}
