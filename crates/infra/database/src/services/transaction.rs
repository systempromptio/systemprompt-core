//! Transactions that run again after a conflict Postgres aborted them for.
//!
//! A wrapper over [`PgDbPool`] retries the whole closure on a serialization
//! failure without going through the dyn-safe trait, and
//! [`retry_transaction_conflicts`] re-runs a transaction aborted as one side
//! of a deadlock (`40P01`) or a serialization conflict (`40001`).
//!
//! The aborted attempt was rolled back and wrote nothing, so the transaction
//! runs again from its first statement: at most
//! [`CONFLICT_RETRY_ATTEMPTS`] times, a short jittered delay apart. Any other
//! error returns at once; a conflict on the last attempt returns
//! [`RepositoryError::ConflictRetriesExhausted`] carrying it as the source.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::RepositoryError;
use crate::repository::PgDbPool;
use sqlx::{Postgres, Transaction};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;
use systemprompt_storage::resilience::classify::Outcome;
use systemprompt_storage::resilience::config::RetryConfig;
use systemprompt_storage::resilience::retry::retry_async;

pub const CONFLICT_RETRY_ATTEMPTS: u32 = 3;

const CONFLICT_RETRY: RetryConfig = RetryConfig {
    max_attempts: CONFLICT_RETRY_ATTEMPTS,
    base_delay: Duration::from_millis(10),
    max_delay: Duration::from_millis(80),
    jitter: true,
};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub async fn with_transaction_retry<F, T>(
    pool: &PgDbPool,
    max_retries: u32,
    f: F,
) -> Result<T, RepositoryError>
where
    T: Send,
    F: for<'c> Fn(&'c mut Transaction<'_, Postgres>) -> BoxFuture<'c, Result<T, RepositoryError>>
        + Send
        + Sync,
{
    let cfg = RetryConfig {
        max_attempts: max_retries.saturating_add(1),
        base_delay: Duration::from_millis(20),
        max_delay: Duration::from_millis(640),
        jitter: false,
    };
    let classify = |err: &RepositoryError| {
        if err.is_serialization_failure() {
            Outcome::Transient { retry_after: None }
        } else {
            Outcome::Permanent
        }
    };
    let attempt = || async {
        let mut tx = pool.begin().await?;
        match f(&mut tx).await {
            Ok(result) => {
                tx.commit().await?;
                Ok(result)
            },
            Err(e) => {
                if let Err(rollback_err) = tx.rollback().await {
                    tracing::error!(error = %rollback_err, "Transaction rollback failed");
                }
                Err(e)
            },
        }
    };
    retry_async(&cfg, "transaction", classify, attempt).await
}

pub async fn retry_transaction_conflicts<T, F, Fut>(
    operation: &'static str,
    transaction: F,
) -> Result<T, RepositoryError>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<T, RepositoryError>>,
{
    let classify = |error: &RepositoryError| {
        if error.is_serialization_failure() {
            Outcome::Transient { retry_after: None }
        } else {
            Outcome::Permanent
        }
    };
    retry_async(&CONFLICT_RETRY, operation, classify, transaction)
        .await
        .map_err(|error| {
            if error.is_serialization_failure() {
                RepositoryError::ConflictRetriesExhausted {
                    operation,
                    attempts: CONFLICT_RETRY_ATTEMPTS,
                    source: Box::new(error),
                }
            } else {
                error
            }
        })
}
