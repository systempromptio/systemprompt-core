//! A member takes over a table recorded to a member the binary no longer
//! compiles: the table and its records go in one install, and every other case
//! is refused with the table, its rows and its records intact.

use std::sync::Arc;

use systemprompt_database::{
    DbPool, MigrationConfig, SchemaInstallReport, SchemaMember, SchemaName, SchemaUnit,
    install_schema_members, install_schema_members_compiled,
};
use systemprompt_extension::{
    ExtensionMetadata, LoaderError, Migration, OrphanTableTakeover, OrphanTakeoverRefusal,
    SchemaDefinition, StandingTag,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_test_fixtures::DisposableDb;

const OWNERS_DDL: &str =
    include_str!("../../../../../../infra/database/schema/schema_table_owners.sql");
const OBJECT_OWNERS_DDL: &str =
    include_str!("../../../../../../infra/database/schema/schema_object_owners.sql");
const PURGE_RECORDS_DDL: &str =
    include_str!("../../../../../../infra/database/schema/schema_purge_records.sql");

const TAKEOVER: OrphanTableTakeover = OrphanTableTakeover {
    table: "legacy_payments",
    former_owner: "payments",
};

fn member(
    id: &'static str,
    standing: StandingTag,
    schemas: Vec<SchemaDefinition>,
    orphan_takeovers: Vec<OrphanTableTakeover>,
) -> Arc<dyn SchemaMember> {
    Arc::new(SchemaUnit {
        metadata: ExtensionMetadata {
            id,
            name: id,
            version: "1.0.0",
        },
        standing,
        schemas,
        migrations: vec![],
        seeds: vec![],
        retirements: vec![],
        cross_tables: vec![],
        purges: vec![],
        reassignments: vec![],
        orphan_takeovers,
    })
}

fn migrating_creator() -> Arc<dyn SchemaMember> {
    Arc::new(SchemaUnit {
        metadata: ExtensionMetadata {
            id: "ledgers",
            name: "ledgers",
            version: "1.0.0",
        },
        standing: StandingTag::Install,
        schemas: vec![],
        migrations: vec![Migration::new(
            1,
            "create_legacy_payments",
            "CREATE TABLE IF NOT EXISTS legacy_payments (id BIGINT PRIMARY KEY);",
        )],
        seeds: vec![],
        retirements: vec![],
        cross_tables: vec![],
        purges: vec![],
        reassignments: vec![],
        orphan_takeovers: vec![],
    })
}

fn ledger() -> Arc<dyn SchemaMember> {
    member(
        "database",
        StandingTag::Core,
        vec![
            SchemaDefinition::new("schema_table_owners", OWNERS_DDL),
            SchemaDefinition::new("schema_object_owners", OBJECT_OWNERS_DDL),
            SchemaDefinition::new("schema_purge_records", PURGE_RECORDS_DDL),
        ],
        vec![],
    )
}

fn payments_table() -> SchemaDefinition {
    SchemaDefinition::new(
        "legacy_payments",
        "CREATE TABLE IF NOT EXISTS legacy_payments (id BIGINT PRIMARY KEY, body TEXT);
         CREATE INDEX IF NOT EXISTS idx_legacy_payments_body ON legacy_payments(body);",
    )
}

fn payments(standing: StandingTag) -> Arc<dyn SchemaMember> {
    member("payments", standing, vec![payments_table()], vec![])
}

fn taker(takeovers: Vec<OrphanTableTakeover>) -> Arc<dyn SchemaMember> {
    member("web", StandingTag::Install, vec![], takeovers)
}

fn ids(names: &[&str]) -> Vec<ExtensionId> {
    names.iter().copied().map(ExtensionId::new).collect()
}

async fn install(
    pool: &DbPool,
    members: Vec<Arc<dyn SchemaMember>>,
    compiled: &[&str],
) -> Result<SchemaInstallReport, LoaderError> {
    install_schema_members_compiled(
        &members,
        &ids(compiled),
        pool.write(),
        &SchemaName::public(),
        MigrationConfig::default(),
    )
    .await
}

async fn scalar(pool: &DbPool, sql: &str) -> Option<String> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_optional(pool.write_pool().as_ref())
        .await
        .expect("probe")
}

async fn table_present(pool: &DbPool) -> bool {
    let probe = "SELECT to_regclass('public.legacy_payments')::text";
    scalar(pool, probe).await.is_some()
}

async fn records(pool: &DbPool) -> (Option<String>, Option<String>) {
    (
        scalar(
            pool,
            "SELECT extension_id FROM schema_table_owners \
             WHERE table_name = 'public.legacy_payments'",
        )
        .await,
        scalar(
            pool,
            "SELECT extension_id FROM schema_object_owners \
             WHERE object_name = 'public.idx_legacy_payments_body'",
        )
        .await,
    )
}

async fn established(name: &str, standing: StandingTag) -> (DisposableDb, DbPool) {
    let database = DisposableDb::empty(name).await;
    let pool = database.test_pool().await;
    install(
        &pool,
        vec![ledger(), payments(standing), taker(vec![])],
        &["database", "payments", "web"],
    )
    .await
    .expect("the former owner installs its table");
    sqlx::query("INSERT INTO legacy_payments (id, body) VALUES (1, 'kept')")
        .execute(pool.write_pool().as_ref())
        .await
        .expect("seed row");
    (database, pool)
}

async fn assert_intact(pool: &DbPool) {
    assert!(table_present(pool).await, "the table stays");
    assert_eq!(
        scalar(pool, "SELECT body FROM legacy_payments WHERE id = 1")
            .await
            .as_deref(),
        Some("kept"),
        "the rows stay"
    );
    assert_eq!(
        records(pool).await,
        (Some("payments".to_owned()), Some("payments".to_owned())),
        "the records stay"
    );
}

fn refusal(err: &LoaderError) -> Option<&OrphanTakeoverRefusal> {
    match err {
        LoaderError::OrphanTakeoverRefused { reason, .. } => Some(reason),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_table_whose_owner_is_not_compiled_is_dropped_with_its_records() {
    let (database, pool) = established("orphan_absent", StandingTag::Install).await;
    assert_eq!(
        records(&pool).await,
        (Some("payments".to_owned()), Some("payments".to_owned()))
    );

    let composition = || vec![ledger(), taker(vec![TAKEOVER])];
    install(&pool, composition(), &["database", "web"])
        .await
        .expect("the takeover installs");

    assert!(!table_present(&pool).await, "the table is dropped");
    assert_eq!(records(&pool).await, (None, None), "its records are gone");

    install(&pool, composition(), &["database", "web"])
        .await
        .expect("the next install is a no-op");
    assert!(!table_present(&pool).await);
    assert_eq!(records(&pool).await, (None, None));

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_compiled_owner_that_is_not_admitted_keeps_its_table() {
    let (database, pool) = established("orphan_disabled", StandingTag::Install).await;

    let err = install(
        &pool,
        vec![ledger(), taker(vec![TAKEOVER])],
        &["database", "payments", "web"],
    )
    .await
    .expect_err("a disabled or withheld owner still owns its data");

    assert_eq!(
        refusal(&err),
        Some(&OrphanTakeoverRefusal::OwnerCompiled),
        "{err:?}"
    );
    assert_intact(&pool).await;

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_admitted_owner_keeps_its_table() {
    let (database, pool) = established("orphan_admitted", StandingTag::Install).await;

    let err = install(
        &pool,
        vec![
            ledger(),
            payments(StandingTag::Install),
            taker(vec![TAKEOVER]),
        ],
        &["database", "payments", "web"],
    )
    .await
    .expect_err("an admitted owner's table is never taken");

    assert_eq!(
        refusal(&err),
        Some(&OrphanTakeoverRefusal::OwnerCompiled),
        "{err:?}"
    );
    assert_intact(&pool).await;

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_takeover_naming_another_former_owner_is_refused() {
    let (database, pool) = established("orphan_mismatch", StandingTag::Install).await;

    let err = install(
        &pool,
        vec![
            ledger(),
            taker(vec![OrphanTableTakeover {
                table: "legacy_payments",
                former_owner: "billing",
            }]),
        ],
        &["database", "web"],
    )
    .await
    .expect_err("the record names another owner");

    assert_eq!(
        refusal(&err),
        Some(&OrphanTakeoverRefusal::OwnerMismatch),
        "{err:?}"
    );
    assert!(err.to_string().contains("recorded to 'payments'"), "{err}");
    assert_intact(&pool).await;

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_member_never_takes_a_core_record() {
    let (database, pool) = established("orphan_core", StandingTag::Core).await;

    let err = install(
        &pool,
        vec![ledger(), taker(vec![TAKEOVER])],
        &["database", "web"],
    )
    .await
    .expect_err("an install member is refused a core record");

    assert_eq!(
        refusal(&err),
        Some(&OrphanTakeoverRefusal::CoreRecord),
        "{err:?}"
    );
    assert_intact(&pool).await;

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_table_a_live_member_declares_is_never_taken() {
    let (database, pool) = established("orphan_declared", StandingTag::Install).await;

    let err = install(
        &pool,
        vec![
            ledger(),
            taker(vec![TAKEOVER]),
            migrating_creator(),
        ],
        &["database", "web", "ledgers"],
    )
    .await
    .expect_err("a table a live member declares is not an orphan");

    let expected = OrphanTakeoverRefusal::DeclaredBy(ExtensionId::new("ledgers"));
    assert_eq!(refusal(&err), Some(&expected), "{err:?}");
    assert_intact(&pool).await;

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kernel_ledgers_and_security_tables_are_refused() {
    let (database, pool) = established("orphan_protected", StandingTag::Install).await;

    for (takeover, expected) in [
        (
            OrphanTableTakeover {
                table: "schema_table_owners",
                former_owner: "database",
            },
            OrphanTakeoverRefusal::KernelLedger,
        ),
        (
            OrphanTableTakeover {
                table: "oauth_clients",
                former_owner: "payments",
            },
            OrphanTakeoverRefusal::SecurityTable,
        ),
    ] {
        let err = install(
            &pool,
            vec![ledger(), taker(vec![takeover])],
            &["database", "web"],
        )
        .await
        .expect_err("a protected table is never taken");
        assert_eq!(refusal(&err), Some(&expected), "{err:?}");
    }
    assert_intact(&pool).await;

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unrecorded_table_is_left_alone() {
    let database = DisposableDb::empty("orphan_unrecorded").await;
    let pool = database.test_pool().await;
    sqlx::query("CREATE TABLE legacy_payments (id BIGINT)")
        .execute(pool.write_pool().as_ref())
        .await
        .expect("an unrecorded table");

    install(
        &pool,
        vec![ledger(), taker(vec![TAKEOVER])],
        &["database", "web"],
    )
    .await
    .expect("a takeover with no record is a no-op");

    assert!(table_present(&pool).await, "it is not dropped");
    assert_eq!(records(&pool).await, (None, None));

    drop(pool);
    database.drop_now().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_that_does_not_know_the_compiled_members_takes_nothing() {
    let (database, pool) = established("orphan_registry", StandingTag::Install).await;

    let err = install_schema_members(
        &[ledger(), taker(vec![TAKEOVER])],
        pool.write(),
        &SchemaName::public(),
        MigrationConfig::default(),
    )
    .await
    .expect_err("without the compiled members a recorded table is not taken");

    assert_eq!(
        refusal(&err),
        Some(&OrphanTakeoverRefusal::RegistryUnknown),
        "{err:?}"
    );
    assert_intact(&pool).await;

    drop(pool);
    database.drop_now().await;
}
