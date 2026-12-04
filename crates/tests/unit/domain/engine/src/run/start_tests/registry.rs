//! The unconfined engine's start path and the sandboxed launcher take their
//! writers' slots in the one per-user writer registry, so each sees the
//! other's live writer: an unconfined session beside a live sandboxed writer
//! gets its own working copy (or, outside a repository, is refused), and a
//! sandboxed run beside a live unconfined writer is refused.

use std::sync::Arc;

use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_engine::run::launcher::{LaunchRefused, Launcher};
use systemprompt_engine::run::{EngineError, SessionIsolation};
use systemprompt_engine::store::Store;
use systemprompt_engine::workspace::isolation::{IsolationError, IsolationRefused};

use super::{engine_over, isolation, on, policies, repository, writing};
use crate::run::support::Scripted;

fn idle() -> Arc<Scripted> {
    Arc::new(Scripted::with(Vec::new()))
}

#[tokio::test]
async fn an_unconfined_start_beside_a_live_sandboxed_writer_is_isolated_or_refused() {
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let data = tempfile::tempdir().unwrap();
    let launcher = Launcher::open(&data.path().join("launcher")).unwrap();
    let _held = launcher.take_writer(&root).unwrap();
    let engine = engine_over(&Store::open_in_memory().unwrap(), data.path(), idle());
    let policies = policies();

    let started = engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await;

    match started {
        Ok(session) => assert!(
            matches!(isolation(&session), SessionIsolation::WorkingCopy { .. }),
            "an unconfined writer shared a checkout a sandboxed run writes"
        ),
        Err(error) => assert!(
            matches!(
                error,
                EngineError::Isolation(IsolationError::Unconfinable { .. })
            ),
            "{error:?}"
        ),
    }
}

#[tokio::test]
async fn an_unconfined_start_beside_a_live_sandboxed_writer_outside_a_repository_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = systemprompt_engine::environment::host::settle(dir.path());
    let data = tempfile::tempdir().unwrap();
    let launcher = Launcher::open(&data.path().join("launcher")).unwrap();
    let _held = launcher.take_writer(&root).unwrap();
    let engine = engine_over(&Store::open_in_memory().unwrap(), data.path(), idle());
    let policies = policies();

    let error = engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap_err();

    assert!(
        matches!(
            &error,
            EngineError::IsolationRefused(IsolationRefused::HeldElsewhere { root: held }) if *held == root
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_sandboxed_run_beside_a_live_unconfined_writer_is_refused() {
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let data = tempfile::tempdir().unwrap();
    let engine = engine_over(&Store::open_in_memory().unwrap(), data.path(), idle());
    let policies = policies();
    let session = engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();
    assert_eq!(isolation(&session), SessionIsolation::None);
    let launcher = Launcher::open(&data.path().join("launcher")).unwrap();

    let refused = launcher.take_writer(&root);

    assert!(
        matches!(&refused, Err(LaunchRefused::SecondWriter { repository }) if *repository == root),
        "{refused:?}"
    );
}
