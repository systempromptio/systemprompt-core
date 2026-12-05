//! `retry_transaction_conflicts` in `services/transaction.rs`: a deadlock or
//! serialization conflict runs the transaction again, a bounded number of
//! times; exhaustion is the typed `ConflictRetriesExhausted` carrying the last
//! conflict as its source; any other error returns at once.

use std::error::Error;
use std::sync::atomic::{AtomicU32, Ordering};

use systemprompt_database::{CONFLICT_RETRY_ATTEMPTS, retry_transaction_conflicts};
use systemprompt_traits::RepositoryError;

fn aborted(sqlstate: &str) -> RepositoryError {
    RepositoryError::Database {
        sqlstate: Some(sqlstate.to_owned()),
        source: "aborted by the server".into(),
    }
}

#[tokio::test]
async fn a_conflict_on_every_attempt_is_the_typed_exhaustion_error() {
    let calls = AtomicU32::new(0);
    let outcome: Result<(), RepositoryError> = retry_transaction_conflicts("test write", || {
        calls.fetch_add(1, Ordering::SeqCst);
        async { Err(aborted("40P01")) }
    })
    .await;

    assert_eq!(calls.load(Ordering::SeqCst), CONFLICT_RETRY_ATTEMPTS);
    let error = outcome.expect_err("every attempt deadlocked");
    let RepositoryError::ConflictRetriesExhausted {
        operation,
        attempts,
        ref source,
    } = error
    else {
        panic!("expected ConflictRetriesExhausted, got {error:?}");
    };
    assert_eq!(operation, "test write");
    assert_eq!(attempts, CONFLICT_RETRY_ATTEMPTS);
    assert_eq!(source.sqlstate(), Some("40P01"));
    assert!(error.source().is_some(), "the last conflict is the source");
    assert!(
        !error.is_serialization_failure(),
        "an exhausted retry is not itself retried by an outer caller"
    );
}

#[tokio::test]
async fn a_serialization_failure_then_success_commits_on_the_second_attempt() {
    let calls = AtomicU32::new(0);
    let outcome = retry_transaction_conflicts("test write", || {
        let attempt = calls.fetch_add(1, Ordering::SeqCst);
        async move {
            if attempt == 0 {
                Err(aborted("40001"))
            } else {
                Ok(attempt)
            }
        }
    })
    .await;

    assert_eq!(outcome.expect("second attempt succeeds"), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn any_other_error_returns_on_the_first_attempt() {
    let calls = AtomicU32::new(0);
    let outcome: Result<(), RepositoryError> = retry_transaction_conflicts("test write", || {
        calls.fetch_add(1, Ordering::SeqCst);
        async { Err(aborted("23505")) }
    })
    .await;

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let error = outcome.expect_err("permanent error");
    assert_eq!(error.sqlstate(), Some("23505"));
}
