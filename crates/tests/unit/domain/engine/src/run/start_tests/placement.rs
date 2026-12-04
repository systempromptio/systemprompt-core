//! Placing a session: the second-writer rule over persisted writers, working
//! copies, and removing them.

use std::sync::Arc;

use serde_json::json;
use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_engine::run::{EngineError, SessionIsolation};
use systemprompt_engine::store::Store;
use systemprompt_engine::workspace::isolation::{
    Cleanup, IsolationError, IsolationRefused, WorkspaceIsolation,
};
use systemprompt_models::session::run::Delivery;

use super::{engine_over, every_session, git, idle, isolation, on, policies, repository, writing};
use crate::run::support::{Scripted, TestGovernor, harness, prompt, text_reply};

#[tokio::test]
async fn a_second_writer_gets_its_own_working_copy_and_neither_sees_the_other() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);

    let first = harness.engine.start(writing(&root, linux)).await.unwrap();
    let second = harness.engine.start(writing(&root, linux)).await.unwrap();

    assert_eq!(isolation(&first), SessionIsolation::None);
    assert_eq!(first.directory, root);
    let SessionIsolation::WorkingCopy { path, branch, .. } = isolation(&second) else {
        panic!("the second writer shares the repository");
    };
    assert_eq!(second.directory, path);
    assert_eq!(branch, format!("session/{}", second.id));
    std::fs::write(first.directory.join("first.txt"), "one\n").unwrap();
    std::fs::write(second.directory.join("second.txt"), "two\n").unwrap();
    assert!(!second.directory.join("first.txt").exists());
    assert!(!first.directory.join("second.txt").exists());
    let mut shared = writing(&root, linux);
    shared.isolation = Some(WorkspaceIsolation::Shared);
    let error = harness.engine.start(shared).await.unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::IsolationRefused(IsolationRefused::SharedWhileWriting { .. })
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_first_session_may_opt_into_a_working_copy() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let mut opted = writing(&root, on(HostPlatform::Linux, &policies));
    opted.isolation = Some(WorkspaceIsolation::Worktree);

    let session = harness.engine.start(opted).await.unwrap();

    assert!(matches!(
        isolation(&session),
        SessionIsolation::WorkingCopy { .. }
    ));
    assert_ne!(session.directory, root);
}

#[tokio::test]
async fn writers_survive_a_restart() {
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let data = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);
    let before = engine_over(&store, data.path(), Arc::new(Scripted::with(Vec::new())));
    let first = before.start(writing(&root, linux)).await.unwrap();
    before.shutdown().await;

    let after = engine_over(&store, data.path(), Arc::new(Scripted::with(Vec::new())));
    let second = after.start(writing(&root, linux)).await.unwrap();

    assert_eq!(isolation(&first), SessionIsolation::None);
    assert!(
        matches!(isolation(&second), SessionIsolation::WorkingCopy { .. }),
        "the restarted engine forgot the first writer"
    );
}

#[tokio::test]
async fn a_linked_working_copy_is_the_same_repository() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let linked_parent = tempfile::tempdir().unwrap();
    let linked =
        systemprompt_engine::environment::host::settle(linked_parent.path()).join("linked");
    git(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            linked.to_str().unwrap(),
        ],
    );
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);

    harness.engine.start(writing(&root, linux)).await.unwrap();
    let second = harness.engine.start(writing(&linked, linux)).await.unwrap();

    assert!(
        matches!(isolation(&second), SessionIsolation::WorkingCopy { .. }),
        "a linked working copy counted as another repository"
    );
}

#[tokio::test]
async fn a_deleted_writer_gives_up_its_slot() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);
    let first = harness.engine.start(writing(&root, linux)).await.unwrap();

    assert!(harness.engine.delete(&first.id).await.unwrap());
    let next = harness.engine.start(writing(&root, linux)).await.unwrap();

    assert_eq!(isolation(&next), SessionIsolation::None);
}

#[tokio::test]
async fn a_base_starting_with_a_dash_is_refused_and_makes_no_session() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let mut opted = writing(&root, on(HostPlatform::Linux, &policies));
    opted.isolation = Some(WorkspaceIsolation::Worktree);
    opted.base = Some("--output=planted".to_owned());

    let error = harness.engine.start(opted).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::Isolation(IsolationError::InvalidBase { .. })
        ),
        "{error:?}"
    );
    assert!(every_session(harness.engine.store()).is_empty());
    assert!(!root.join("planted").exists());
}

#[tokio::test]
async fn cleanup_is_refused_while_the_branch_holds_unpushed_work() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let mut opted = writing(&root, on(HostPlatform::Linux, &policies));
    opted.isolation = Some(WorkspaceIsolation::Worktree);
    let session = harness.engine.start(opted).await.unwrap();
    std::fs::write(session.directory.join("work.txt"), "held\n").unwrap();
    git(&session.directory, &["add", "."]);
    git(&session.directory, &["commit", "-q", "-m", "held work"]);

    let error = harness
        .engine
        .remove_working_copy(&session.id, Cleanup::IfNothingHeld)
        .await
        .unwrap_err();

    match error {
        EngineError::Isolation(IsolationError::CleanupRefused { held, .. }) => {
            assert_eq!(held.unpushed_commits.len(), 1);
        },
        other => panic!("cleanup was not refused: {other:?}"),
    }
    assert!(session.directory.exists());
    let removed = harness
        .engine
        .remove_working_copy(&session.id, Cleanup::Confirmed)
        .await
        .unwrap();
    assert!(removed);
    assert!(!session.directory.exists());
}

#[tokio::test]
async fn cleanup_refuses_a_recorded_path_or_branch_that_is_not_the_sessions_own() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let mut opted = writing(&root, on(HostPlatform::Linux, &policies));
    opted.isolation = Some(WorkspaceIsolation::Worktree);
    let session = harness.engine.start(opted).await.unwrap();
    let SessionIsolation::WorkingCopy { path, branch, .. } = isolation(&session) else {
        panic!("no working copy");
    };
    let tamper = |path: &std::path::Path, branch: &str| {
        let mut recorded = session.metadata["isolation"].clone();
        recorded["path"] = json!(path);
        recorded["branch"] = json!(branch);
        harness
            .engine
            .store()
            .update_session(&session.id, |stored| {
                stored.metadata.insert("isolation".to_owned(), recorded);
            })
            .unwrap();
    };

    for (path, branch) in [(root.as_path(), branch.as_str()), (path.as_path(), "main")] {
        tamper(path, branch);
        let error = harness
            .engine
            .remove_working_copy(&session.id, Cleanup::Confirmed)
            .await
            .unwrap_err();
        assert!(
            matches!(error, EngineError::UnexpectedWorkingCopy { .. }),
            "{error:?}"
        );
    }
    assert!(root.join("README").exists());
    assert!(path.exists());
    assert_eq!(git(&root, &["branch", "--list", "main"]), "* main");
}

#[tokio::test]
async fn cleanup_is_refused_while_the_session_runs() {
    let transport = Arc::new(Scripted::held(vec![(200, text_reply("done"))]));
    let harness = harness(Arc::new(TestGovernor::default()), Arc::clone(&transport));
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let mut opted = writing(&root, on(HostPlatform::Linux, &policies));
    opted.isolation = Some(WorkspaceIsolation::Worktree);
    let session = harness.engine.start(opted).await.unwrap();
    harness
        .engine
        .store()
        .set_title(&session.id, "test session")
        .unwrap();
    let mut input = prompt(&harness, &session.id, "Work", Delivery::Steer);
    input.directory = session.directory.clone();
    harness.engine.prompt(input).await.unwrap();
    transport.first_sent.notified().await;

    let error = harness
        .engine
        .remove_working_copy(&session.id, Cleanup::Confirmed)
        .await
        .unwrap_err();

    assert!(matches!(error, EngineError::Busy { .. }), "{error:?}");
    assert!(session.directory.exists());
    transport.release.notify_one();
    harness.engine.shutdown().await;
}
