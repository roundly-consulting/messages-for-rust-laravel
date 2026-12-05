use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("people", |table| {
            table.id();
            table.string("name").nullable();
            table.string("password").default("");
            table.string("remember_token").nullable();
        })
        .await?;
    tx.schema()
        .create("companies", |table| {
            table.id();
        })
        .await
}
