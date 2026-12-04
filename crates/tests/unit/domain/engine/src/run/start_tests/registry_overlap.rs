//! A registry lock this process holds counts as its own only when it is the
//! exact slot of the starting root. A slot of this process that merely
//! overlaps the blocking root (an unconfined session in `/w/x`, while a
//! sandboxed writer holds `/w/y`) never lets a new unconfined session in
//! `/w` start without a slot: it is isolated or refused.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_engine::run::launcher::Launcher;
use systemprompt_engine::run::{EngineError, SessionIsolation};
use systemprompt_engine::store::Store;
use systemprompt_engine::workspace::isolation::IsolationRefused;

use super::{engine_over, isolation, on, policies, repository, writing};
use crate::run::support::Scripted;

fn quiet() -> Arc<Scripted> {
    Arc::new(Scripted::with(Vec::new()))
}

fn tree() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let w = systemprompt_engine::environment::host::settle(dir.path());
    for name in ["x", "y"] {
        std::fs::create_dir(w.join(name)).unwrap();
    }
    (dir, w)
}

fn held_elsewhere(started: &Result<impl std::fmt::Debug, EngineError>, at: &Path) {
    assert!(
        matches!(
            started,
            Err(EngineError::IsolationRefused(IsolationRefused::HeldElsewhere { root })) if root == at
        ),
        "{started:?}"
    );
}

#[tokio::test]
async fn an_overlapping_slot_of_this_process_does_not_let_a_holder_of_both_start() {
    let (_dir, w) = tree();
    let data = tempfile::tempdir().unwrap();
    let engine = engine_over(&Store::open_in_memory().unwrap(), data.path(), quiet());
    let policies = policies();
    let _first = engine
        .start(writing(&w.join("x"), on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();
    let launcher = Launcher::open(&data.path().join("launcher")).unwrap();
    let _sandboxed = launcher.take_writer(&w.join("y")).unwrap();

    let started = engine
        .start(writing(&w, on(HostPlatform::Linux, &policies)))
        .await;

    held_elsewhere(&started, &w);
}

#[tokio::test]
async fn an_ancestor_or_a_descendant_held_by_another_refuses_the_start() {
    let (_dir, w) = tree();
    let data = tempfile::tempdir().unwrap();
    let engine = engine_over(&Store::open_in_memory().unwrap(), data.path(), quiet());
    let policies = policies();
    let launcher = Launcher::open(&data.path().join("launcher")).unwrap();

    let above = launcher.take_writer(&w).unwrap();
    let inside = engine
        .start(writing(&w.join("x"), on(HostPlatform::Linux, &policies)))
        .await;
    held_elsewhere(&inside, &w);
    drop(above);

    let _below = launcher.take_writer(&w.join("y")).unwrap();
    let holding = engine
        .start(writing(&w, on(HostPlatform::Linux, &policies)))
        .await;
    held_elsewhere(&holding, &w);
}

#[tokio::test]
async fn the_same_root_held_by_this_process_is_left_to_the_store_rule() {
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let data = tempfile::tempdir().unwrap();
    let engine = engine_over(&Store::open_in_memory().unwrap(), data.path(), quiet());
    let policies = policies();
    let first = engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();
    assert_eq!(isolation(&first), SessionIsolation::None);

    let second = engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();

    assert!(matches!(
        isolation(&second),
        SessionIsolation::WorkingCopy { .. }
    ));
}
