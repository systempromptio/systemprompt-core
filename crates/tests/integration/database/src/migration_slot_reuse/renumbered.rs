//! A database that applied a migration at the slot it held before it was
//! renumbered (database `010_schema_table_owners`, now 018; logging
//! `013_logs_user_id_not_null`, now 014) carries that slot's name and
//! checksum. The slot now holds another migration, so the next run is refused
//! `MigrationSlotReused`, naming both, and nothing runs: such a database is
//! reset, never silently skipped past.
use super::*;

const DATABASE_010: &str = include_str!(
    "../../../../../infra/database/schema/migrations/010_trace_facts_skip_system_trace.sql"
);
const DATABASE_018: &str =
    include_str!("../../../../../infra/database/schema/migrations/018_schema_table_owners.sql");
const LOGGING_013: &str = include_str!(
    "../../../../../infra/logging/schema/migrations/013_trace_facts_skip_system_trace.sql"
);
const LOGGING_014: &str =
    include_str!("../../../../../infra/logging/schema/migrations/014_logs_user_id_not_null.sql");

struct Renumbered {
    version: u32,
    old_name: &'static str,
    old_sql: &'static str,
    new_name: &'static str,
    new_sql: &'static str,
    moved_to: u32,
}

const RENUMBERED: [Renumbered; 2] = [
    Renumbered {
        version: 10,
        old_name: "schema_table_owners",
        old_sql: DATABASE_018,
        new_name: "trace_facts_skip_system_trace",
        new_sql: DATABASE_010,
        moved_to: 18,
    },
    Renumbered {
        version: 13,
        old_name: "logs_user_id_not_null",
        old_sql: LOGGING_014,
        new_name: "trace_facts_skip_system_trace",
        new_sql: LOGGING_013,
        moved_to: 14,
    },
];

async fn applied_at_the_old_slot(f: &Fixture, slot: &Renumbered) {
    let old = SlotExt {
        id: f.ext_id,
        table: f.table,
        schema_sql: f.schema_sql,
        migrations: vec![Migration::new(slot.version, slot.old_name, f.create_sql)],
    };
    MigrationService::new(f.db.write())
        .run_pending_migrations(member(old).as_ref())
        .await
        .expect("the old layout applies its slot");
    let checksum = Migration::new(slot.version, slot.old_name, slot.old_sql).checksum();
    query("UPDATE extension_migrations SET checksum = $3 WHERE extension_id = $1 AND version = $2")
        .bind(f.ext_id)
        .bind(i32::try_from(slot.version).expect("a small version"))
        .bind(checksum)
        .execute(&f.pool)
        .await
        .expect("the ledger row carries the old slot's checksum");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_database_carrying_a_renumbered_slot_is_refused_by_name() {
    for slot in &RENUMBERED {
        let f = fixture().await;
        applied_at_the_old_slot(&f, slot).await;

        let current = SlotExt {
            id: f.ext_id,
            table: f.table,
            schema_sql: f.schema_sql,
            migrations: vec![
                Migration::new(slot.version, slot.new_name, slot.new_sql),
                Migration::new(slot.moved_to, slot.old_name, slot.old_sql),
            ],
        };
        let err = MigrationService::new(f.db.write())
            .run_pending_migrations(member(current).as_ref())
            .await
            .expect_err("a renumbered slot must fail loudly");
        match err {
            LoaderError::MigrationSlotReused {
                version,
                ref stored_name,
                ref current_name,
                ..
            } => {
                assert_eq!(version, slot.version);
                assert_eq!(stored_name, slot.old_name);
                assert_eq!(current_name, slot.new_name);
            },
            other => panic!("expected MigrationSlotReused, got {other:?}"),
        }
        assert_eq!(
            applied_versions(&f.pool, f.ext_id).await,
            vec![i32::try_from(slot.version).expect("a small version")],
            "nothing past the refused slot is applied"
        );
        f.finish().await;
    }
}
