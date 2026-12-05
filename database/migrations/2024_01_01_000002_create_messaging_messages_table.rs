//! Messages: a sender (none for a system notice), the body, an optional parent (a reply), the
//! type and the meta (quote snapshot, edit stamp, system replacements). Soft-deleted (unsent).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("messaging_messages", |table| {
            table.id();
            table.foreign_id("thread_id").references("messaging_threads").cascade_on_delete();
            table.nullable_morphs("sender");
            table.text("message");
            table.timestamps();
            table.soft_deletes();
            table
                .foreign_id("parent_message_id")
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
