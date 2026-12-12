//! Who takes part in a thread: the participating model, its role, and its read pointer
//! (`last_read_message_id`, with `read_at` as the fallback once that message is pruned).
//! Soft-deleted when they leave.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("messaging_participants", |table| {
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
            table.morphs("participant");
            #[cfg(feature = "uuid-keys")]
            table.uuid_morphs("participant");
            #[cfg(feature = "ulid-keys")]
            table.ulid_morphs("participant");
            table.timestamp("read_at").nullable();
            table.timestamps();
            table.soft_deletes();
            // No foreign key: the pointer outlives a pruned message.
            #[cfg(not(any(feature = "uuid-ids", feature = "ulid-ids")))]
            table.big_integer("last_read_message_id").nullable();
            #[cfg(feature = "uuid-ids")]
            table.uuid("last_read_message_id").nullable();
            #[cfg(feature = "ulid-ids")]
            table.ulid("last_read_message_id").nullable();
            table.string("role").nullable();
        })
        .await
}
