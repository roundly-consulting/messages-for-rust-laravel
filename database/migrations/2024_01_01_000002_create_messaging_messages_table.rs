//! Messages: a sender (none for a system notice), the body, an optional parent (a reply), the
//! type and the meta (quote snapshot, edit stamp, system replacements). Soft-deleted (unsent).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("messaging_messages", |table| {
            #[cfg(not(any(feature = "uuid-ids", feature = "ulid-ids")))]
            table.id();
            #[cfg(feature = "uuid-ids")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-ids")]
            table.ulid("id").primary();
            #[cfg(not(any(feature = "uuid-ids", feature = "ulid-ids")))]
            table.foreign_id("thread_id").references("messaging_threads").cascade_on_delete();
            #[cfg(feature = "uuid-ids")]
            table.foreign_uuid("thread_id").references("messaging_threads").cascade_on_delete();
            #[cfg(feature = "ulid-ids")]
            table.foreign_ulid("thread_id").references("messaging_threads").cascade_on_delete();
            #[cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
            table.nullable_morphs("sender");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("sender");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("sender");
            table.text("message");
            table.timestamps();
            table.soft_deletes();
            #[cfg(not(any(feature = "uuid-ids", feature = "ulid-ids")))]
            table
                .foreign_id("parent_message_id")
                .nullable()
                .references("messaging_messages")
                .null_on_delete();
            #[cfg(feature = "uuid-ids")]
            table
                .foreign_uuid("parent_message_id")
                .nullable()
                .references("messaging_messages")
                .null_on_delete();
            #[cfg(feature = "ulid-ids")]
            table
                .foreign_ulid("parent_message_id")
                .nullable()
                .references("messaging_messages")
                .null_on_delete();
            table.string("type").default("text").index();
            table.json("meta").nullable();
            // The newest-message lookup: a thread's messages by (created_at, id).
            table
                .index(["thread_id", "created_at", "id"])
                .name("messaging_messages_thread_latest_index");
        })
        .await
}
