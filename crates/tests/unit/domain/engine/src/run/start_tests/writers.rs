//! Writer slots: counted and taken in one store transaction, moved with the
//! session's directory, released when the session ends or its holder stops,
//! and taken again only through the second-writer rule.

use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_engine::run::{Engine, EngineError, PromptInput, SessionIsolation};
use systemprompt_engine::store::Store;
use systemprompt_engine::workspace::isolation::IsolationRefused;
use systemprompt_models::session::NewSession;
use systemprompt_models::session::run::Delivery;

use super::{engine_over, git, isolation, on, policies, repository, writing};
use crate::run::support::{Scripted, text_reply, wait_idle};

fn input(session: &systemprompt_engine::store::SessionId, directory: &Path) -> PromptInput {
    PromptInput {
        session_id: session.clone(),
        directory: directory.to_path_buf(),
        text: "Work".to_owned(),
        attachments: Vec::new(),
        agent: None,
        resume_agent: None,
        model: None,
        delivery: Delivery::Steer,
        form: None,
        effort: None,
        approval: None,
        activate: Vec::new(),
    }
}

fn replying(count: usize) -> Arc<Scripted> {
    Arc::new(Scripted::with(
        (0..count).map(|_| (200, text_reply("ok"))).collect(),
    ))
}

fn refused_as_second_writer(error: &EngineError) -> bool {
    matches!(
        error,
        EngineError::IsolationRefused(IsolationRefused::SharedWhileWriting { .. })
    )
}

#[tokio::test]
async fn two_engines_over_one_store_never_both_take_the_checkout() {
    for _ in 0..5 {
        let repo = repository();
        let root = systemprompt_engine::environment::host::settle(repo.path());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sessions.db");
        let (a, b) = (Store::open(&file).unwrap(), Store::open(&file).unwrap());
        let first = engine_over(&a, &dir.path().join("a"), replying(0));
        let second = engine_over(&b, &dir.path().join("b"), replying(0));
        let policies = policies();
        let linux = on(HostPlatform::Linux, &policies);

        let (one, two) = tokio::join!(
            first.start(writing(&root, linux)),
            second.start(writing(&root, linux))
        );

        let shared = [one.unwrap(), two.unwrap()]
            .iter()
            .filter(|session| isolation(session) == SessionIsolation::None)
            .count();
        assert_eq!(shared, 1, "both engines took the checkout");
    }
}

#[tokio::test]
async fn a_slot_whose_holder_stopped_is_released_at_start_up() {
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let data = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let engine = engine_over(&store, data.path(), replying(0));
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);
    let first = engine.start(writing(&root, linux)).await.unwrap();
    store
        .update_session(&first.id, |session| {
            session.metadata.insert(
                "writer_holder".to_owned(),
                json!(data.path().join("data/holders/1-1.lock")),
            );
        })
        .unwrap();

    let restarted = engine_over(&store, data.path(), replying(0));
    let second = restarted.start(writing(&root, linux)).await.unwrap();

    assert_eq!(isolation(&second), SessionIsolation::None);
    let first = store.get_session(&first.id).unwrap().unwrap();
    assert!(
        !first.metadata.contains_key("writes_in"),
        "{:?}",
        first.metadata
    );
}

#[tokio::test]
async fn a_released_or_unarchived_writer_takes_its_slot_again_only_through_the_rule() {
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let data = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let engine = engine_over(&store, data.path(), replying(0));
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);
    let first = engine.start(writing(&root, linux)).await.unwrap();
    engine.release_writer(&first.id).await.unwrap();
    let second = engine.start(writing(&root, linux)).await.unwrap();
    assert_eq!(isolation(&second), SessionIsolation::None);

    let again = engine.prompt(input(&first.id, &root)).await.unwrap_err();
    assert!(refused_as_second_writer(&again), "{again:?}");

    store.set_archived(&second.id, true).unwrap();
    let third = engine.start(writing(&root, linux)).await.unwrap();
    assert_eq!(isolation(&third), SessionIsolation::None);
    store.set_archived(&second.id, false).unwrap();
    let unarchived = engine.prompt(input(&second.id, &root)).await.unwrap_err();
    assert!(refused_as_second_writer(&unarchived), "{unarchived:?}");
}

#[tokio::test]
async fn a_prompt_that_moves_a_writer_moves_its_slot() {
    let (one, two) = (repository(), repository());
    let first_repo = systemprompt_engine::environment::host::settle(one.path());
    let second_repo = systemprompt_engine::environment::host::settle(two.path());
    let data = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let engine: Engine = engine_over(&store, data.path(), replying(1));
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);
    let mover = engine.start(writing(&first_repo, linux)).await.unwrap();
    store.set_title(&mover.id, "test session").unwrap();
    let mut events = engine.subscribe();

    engine.prompt(input(&mover.id, &second_repo)).await.unwrap();
    wait_idle(&mut events, &mover.id).await;

    let moved = store.get_session(&mover.id).unwrap().unwrap();
    let common = git(
        &second_repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    );
    assert_eq!(
        moved.metadata.get("writes_in"),
        Some(&json!(systemprompt_engine::environment::host::settle(
            std::path::Path::new(&common)
        )))
    );
    let into_first = engine.start(writing(&first_repo, linux)).await.unwrap();
    assert_eq!(isolation(&into_first), SessionIsolation::None);
    let into_second = engine.start(writing(&second_repo, linux)).await.unwrap();
    assert!(matches!(
        isolation(&into_second),
        SessionIsolation::WorkingCopy { .. }
    ));
}

#[tokio::test]
async fn a_placement_a_stopped_process_left_unfinished_is_refused_and_its_copy_removed() {
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let data = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let project = store.ensure_project(&root, "repo").unwrap();
    let mut new = NewSession::new(project.id, &root);
    new.metadata
        .insert("mode".to_owned(), json!("unrestricted"));
    new.metadata
        .insert("isolation".to_owned(), json!({"kind": "pending"}));
    new.metadata.insert(
        "writer_holder".to_owned(),
        json!(data.path().join("data/holders/1-1.lock")),
    );
    let left = store.create_session(new).unwrap();
    let orphan = data
        .path()
        .join("data")
        .join("worktrees")
        .join(left.id.as_str());
    let branch = format!("session/{}", left.id);
    git(
        &root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &branch,
            orphan.to_str().unwrap(),
        ],
    );
    let engine = engine_over(&store, data.path(), replying(0));
    let policies = policies();

    engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();

    let left = store.get_session(&left.id).unwrap().unwrap();
    assert!(left.metadata.contains_key("refused"), "{:?}", left.metadata);
    assert!(!orphan.exists(), "the orphaned working copy was kept");
}

#[tokio::test]
async fn an_unreadable_placement_runs_no_turn() {
    let data = tempfile::tempdir().unwrap();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let store = Store::open_in_memory().unwrap();
    let engine = engine_over(&store, data.path(), replying(1));
    let session = engine.create(&root).await.unwrap();
    store
        .update_session(&session.id, |session| {
            session
                .metadata
                .insert("isolation".to_owned(), json!("not a placement"));
        })
        .unwrap();

    let error = engine.prompt(input(&session.id, &root)).await.unwrap_err();

    assert!(
        matches!(error, EngineError::UnreadableRecord { .. }),
        "{error:?}"
    );
}
