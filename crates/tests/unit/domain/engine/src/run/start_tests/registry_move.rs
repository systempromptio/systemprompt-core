//! A session's registry slot follows it when a prompt moves it to another
//! root: the new root's slot is taken before the old one is released, so the
//! session is recorded as writer of a root only while it holds that root's
//! slot. A fork that becomes a writer takes its root's slot as a start does.

use std::path::Path;
use std::sync::Arc;

use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_engine::run::launcher::Launcher;
use systemprompt_engine::run::{PromptInput, SessionIsolation};
use systemprompt_engine::store::{SessionId, Store};
use systemprompt_models::session::run::Delivery;

use super::{engine_over, isolation, on, policies, repository, writing};
use crate::run::support::{Scripted, text_reply, wait_idle};

fn input(session: &SessionId, directory: &Path) -> PromptInput {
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

#[tokio::test]
async fn a_prompt_in_another_root_takes_that_roots_slot_and_frees_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let w = std::fs::canonicalize(dir.path()).unwrap();
    let (a, b) = (w.join("a"), w.join("b"));
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let data = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let replies = Arc::new(Scripted::with(vec![(200, text_reply("ok"))]));
    let engine = engine_over(&store, data.path(), replies);
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);
    let mover = engine.start(writing(&a, linux)).await.unwrap();
    store.set_title(&mover.id, "test session").unwrap();
    let mut events = engine.subscribe();

    engine.prompt(input(&mover.id, &b)).await.unwrap();
    wait_idle(&mut events, &mover.id).await;

    let launcher = Launcher::open(&data.path().join("launcher")).unwrap();
    assert!(
        launcher.take_writer(&b).is_err(),
        "a sandboxed writer took the root the moved session writes"
    );
    let _second = engine.start(writing(&a, linux)).await.unwrap();
    assert!(
        launcher.take_writer(&a).is_err(),
        "a new session at the old root started without its slot"
    );
}

#[tokio::test]
async fn a_fork_that_takes_the_checkout_takes_its_slot() {
    let repo = repository();
    let root = std::fs::canonicalize(repo.path()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let engine = engine_over(&store, data.path(), Arc::new(Scripted::with(Vec::new())));
    let policies = policies();
    let source = engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();
    engine.release_writer(&source.id).await.unwrap();

    let fork = engine.fork(&source.id, None).await.unwrap();

    assert_eq!(isolation(&fork), SessionIsolation::None);
    let launcher = Launcher::open(&data.path().join("launcher")).unwrap();
    assert!(
        launcher.take_writer(&root).is_err(),
        "a fork recorded as the checkout's writer holds no slot"
    );
}
