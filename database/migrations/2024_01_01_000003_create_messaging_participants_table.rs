//! Who takes part in a thread: the participating model, its role, and its read pointer
//! (`last_read_message_id`, with `read_at` as the fallback once that message is pruned).
//! Soft-deleted when they leave.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("messaging_participants", |table| {
            table.id();
            table.foreign_id("thread_id").references("messaging_threads").cascade_on_delete();
            table.morphs("participant");
            table.timestamp("read_at").nullable();
            table.timestamps();
            table.soft_deletes();
            // No foreign key: the pointer outlives a pruned message.
            table.big_integer("last_read_message_id").nullable();
            table.string("role").nullable();
        })
        .await
}
