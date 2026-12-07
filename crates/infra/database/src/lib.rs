//! # systemprompt-database
//!
//! `PostgreSQL` infrastructure for systemprompt.io: a thin `SQLx`-backed pool,
//! generic repository traits, dynamic-query primitives for admin tooling, and
//! lifecycle helpers (schema installation, extension migrations, validation).
//!
//! ## Public API surface
//!
//! - [`Database`] / [`DbPool`] — owned pool wrapper with optional split
//!   read/write providers.
//! - [`DatabaseProvider`] — dyn-safe trait abstracting
//!   query/execute/transaction primitives across providers (currently only
//!   `PostgreSQL`).
//! - [`PostgresProvider`] — the `PostgreSQL` implementation.
//! - [`DatabaseResult`] — result alias over the workspace's single
//!   [`systemprompt_traits::RepositoryError`].
//! - [`MigrationService`], [`install_admitted_schemas`] — lifecycle helpers
//!   driving extension-supplied DDL.
//! - [`DatabaseAdminService`], [`QueryExecutor`], [`AdminSql`],
//!   [`SafeIdentifier`] — admin/introspection layer used by the CLI.
//! - The connection and transaction retries run on
//!   [`systemprompt_storage::resilience`].
//!
//! ## Feature flags
//!
//! This crate currently has no Cargo features; everything compiles
//! unconditionally. The `[package.metadata.docs.rs]` block is in place so
//! `--all-features` documentation builds remain stable as features are added.
//!
//! ## sqlx allowlist
//!
//! Static SQL goes through the compile-time-verified `sqlx::query!` /
//! `query_as!` / `query_scalar!` macros. Runtime/dynamic SQL is contained to
//! two paths whose contract is dynamic SQL by design; the `lint-sqlx` gate
//! allows runtime `sqlx::query` only there:
//!
//! - `src/admin/` — admin CLI surfaces (introspection, restricted query
//!   executor) where the SQL is the user input.
//! - `src/services/postgres/` — the dyn-safe `DatabaseProvider` implementation,
//!   transaction wrapper, type-erased helpers and `PostgreSQL` schema
//!   introspection.
//! - `src/projection/` — `drain_with_sql` calls the projector function the
//!   caller names (validated as a bare identifier); the name is the only
//!   dynamic part and no value is interpolated.
//!
//! Every other call site uses verified macros.
//!
//! ## Data paradigm
//!
//! [`projection`] documents the rule every analytics-shaped read follows:
//! store the answer when the row is written, read the stored answer. Raw
//! ledger tables are read by projectors and single-entity detail queries
//! only; the queue, drainer and backfill detector that make that hold live
//! there and in [`backfill_statements`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod admin;
pub mod error;
pub mod extension;
pub mod lifecycle;
pub mod models;
pub mod projection;
/// The one `PostgreSQL` identifier quoter.
pub mod quoting;
#[macro_use]
pub mod repository;
pub mod services;

pub use extension::DatabaseExtension;
pub use quoting::quote_identifier;

pub use models::{
    ColumnInfo, DatabaseInfo, DatabaseQuery, DatabaseTransaction, DbValue, FromDbValue, IndexInfo,
    JsonRow, QueryResult, QueryRow, QuerySelector, TableInfo, ToDbValue, escape_like,
    parse_database_datetime,
};

pub use services::{
    BoxFuture, BudgetedDb, CONFLICT_RETRY_ATTEMPTS, ConflictRetry, Database, DatabaseCliDisplay,
    DatabaseExt, DatabaseProvider, DbPool, PoolConfig, PostgresProvider, SchemaEpoch,
    SerializationConflict, SqlExecutor, retry_conflicts, retry_transaction_conflicts,
    with_transaction_retry,
};

pub use services::{
    BudgetError, CHILD_POOL_CONNECTIONS, ConnectionBudget, DrainNext, HubEvent, HubNotification,
    HubSubscription, ListenLink, MIN_SESSION_CONNECTIONS, NotificationHub, PinnedPools, PollWake,
    PoolSeat, PoolShape, PoolSizes, WakeReason,
};

pub use error::DatabaseResult;
pub use lifecycle::{
    AbsentMemberTable, AppliedMigration, BOOTSTRAP_ADVISORY_LOCK_KEY, BackfillStatement,
    BaselineStamp, BootstrapLockGuard, BootstrapLockTimeout, ChecksumDrift, DeferredForeignKey,
    ExpensiveStatement, ExtensionMigrationStatus, FkDeferralError, ForeignKeyDrift, FreshnessCheck,
    HOT_TABLES, HeldBackMember, InstallRefusal, MarkAppliedOutcome, MigrationConfig, MigrationCost,
    MigrationResult, MigrationService, MigrationStatus, OrphanMigrationLedger, OrphanedMigration,
    PROJECTION_BACKLOG, PendingMigration, RETRYABLE_SQLSTATES, RepairResult, ReplicaStatus,
    SCHEMA_INSTALL_RELEASE, SCHEMA_INSTALL_STAMP, SchemaAhead, SchemaCurrency, SchemaInstallReport,
    SchemaMember, SchemaName, SchemaNameError, SchemaResidue, SchemaUnit, SlotCollision,
    SplitCreateTable, SupersededInstall, TombstonedSlot, UndeclaredTable, audit_migration_cost,
    audit_one, audit_schema_residue, backfill_statements, check_migration_references,
    check_trigger_routines, install_admitted_schemas, install_schema_members,
    install_schema_members_compiled, is_retirement, is_retryable_lock_conflict,
    is_retryable_sqlstate, projection_tables, replica_status, schema_catalog_digest,
    schema_currency, schema_members, split_create_table_foreign_keys, validate_column_exists,
    validate_database_connection, validate_table_exists, validate_write_pool_is_primary,
};
pub use repository::{
    CLAIM_DEAD_PEER_SECS, CoordinationRepositories, CreateServiceInput, EXTENSION_LOCK_CLASS,
    INSTANCE_CLAIM_CLASS, INSTANCE_DEAD_AFTER_SECS, InstanceClaim, InstanceClaimError,
    InstanceLeaseRepository, OUTBOX_BACKLOG_LOCK_CLASS, PLANE_NOT_APPLIED_HINT,
    PROCESS_OWNERSHIP_CHANNEL, PgConfigVersion, PgDbPool, PlaneTransaction, ProcessOwner,
    ProcessOwnershipWake, Reaped, ReapedService, ReleaseGate, ReleaseRun, ReleaseStampError,
    ReleaseStampRepository, RoleCount, ServiceConfig, ServiceModule, ServiceRepository,
    ServiceStatus, SessionAdvisoryLock, SessionAdvisoryLocks, StampOutcome,
    UpsertServiceProcessInput, find_config_plane_applied, record_config_plane_applied, release_key,
    with_change_context,
};

pub use admin::{
    AdminSql, AdminSqlError, DEFAULT_READONLY_ROW_LIMIT, DatabaseAdminService, IdentifierError,
    QueryExecutor, QueryExecutorError, SafeIdentifier,
};

use std::sync::Arc;

use systemprompt_traits::DatabaseHandle;

impl DatabaseHandle for Database {
    fn is_connected(&self) -> bool {
        !self.pool().is_closed() && !self.write_pool().is_closed()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn into_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync> {
        self
    }
}

/// The handle a command host or resolution hands out is not this crate's
/// database.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("the database handle is not a systemprompt database pool")]
pub struct ForeignDatabaseHandle;

#[expect(
    clippy::map_err_ignore,
    reason = "a failed downcast hands back the handle itself, which carries no error to keep"
)]
pub fn pool_from_handle(handle: Arc<dyn DatabaseHandle>) -> Result<DbPool, ForeignDatabaseHandle> {
    handle
        .into_any()
        .downcast::<Database>()
        .map_err(|_| ForeignDatabaseHandle)
}
