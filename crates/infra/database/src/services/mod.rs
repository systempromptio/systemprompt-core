//! Service layer: provider abstraction, owned [`Database`] handle,
//! budgeted job transactions, transaction helpers, batch execution, and CLI
//! display traits.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod budgeted;
pub mod database;
pub mod display;
pub mod executor;
pub mod postgres;
pub mod provider;
pub mod schema_linter;
pub mod transaction;

pub use budgeted::BudgetedDb;
pub use database::{Database, DatabaseExt, DbPool};
pub use display::DatabaseCliDisplay;
pub use executor::SqlExecutor;
pub use postgres::PostgresProvider;
pub use postgres::budget::{
    BudgetError, CHILD_POOL_CONNECTIONS, ConnectionBudget, MIN_SESSION_CONNECTIONS, PinnedPools,
    PoolSeat, PoolShape, PoolSizes,
};
pub use postgres::connection::{PoolConfig, SchemaEpoch};
pub use postgres::listener::{
    DrainNext, HubEvent, HubNotification, HubSubscription, ListenLink, NotificationHub, PollWake,
    WakeReason,
};
pub use postgres::transaction::PostgresTransaction;
pub use provider::DatabaseProvider;
pub use schema_linter::{
    LintError, LintSeverity, created_table_names, lint_declarative_schema, lint_declarative_schemas,
};
pub use transaction::{
    BoxFuture, CONFLICT_RETRY_ATTEMPTS, ConflictRetry, SerializationConflict, retry_conflicts,
    retry_transaction_conflicts, with_transaction_retry,
};
