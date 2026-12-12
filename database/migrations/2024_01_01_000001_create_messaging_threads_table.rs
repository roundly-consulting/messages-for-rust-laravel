//! Conversations: group threads (named, public or private, open to join or invite only) and
//! direct threads between two models (keyed by `direct_key`), optionally inside a context model.
//! Soft-deleted. The PHP twin's final schema in one migration.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("messaging_threads", |table| {
            #[cfg(not(any(feature = "uuid-ids", feature = "ulid-ids")))]
            table.id();
            #[cfg(feature = "uuid-ids")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-ids")]
            table.ulid("id").primary();
            table.string("name").nullable();
            table.boolean("is_public").default("0");
            table.boolean("everyone_can_join").default("0");
            table.timestamp("last_activity_at");
            table.timestamps();
            table.soft_deletes();
            table.timestamp("archived_at").nullable();
            table.boolean("is_direct").default("0").index();
            // The participants' pair key: one direct thread per pair (per context).
            table.string("direct_key").length(600).nullable().unique();
            // The newest message, kept by the package; no foreign key (the message may be pruned).
            #[cfg(not(any(feature = "uuid-ids", feature = "ulid-ids")))]
            table.big_integer("last_message_id").nullable();
            #[cfg(feature = "uuid-ids")]
            table.uuid("last_message_id").nullable();
            #[cfg(feature = "ulid-ids")]
            table.ulid("last_message_id").nullable();
            #[cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
            table.nullable_morphs("context");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("context");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("context");
        })
        .await
}
