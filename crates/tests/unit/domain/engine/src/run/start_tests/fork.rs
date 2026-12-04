//! Forking: a fork is placed as a new session is, with a sandbox context of
//! its own and none of its source's grants or writer slot.

use serde_json::json;
use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_engine::environment::{
    AbsolutePath, PathAccess, PolicyWidening, SandboxPolicy, SandboxPreset, WidenPolicyRequest,
};
use systemprompt_engine::run::{ConfinementRefused, EngineError, SessionIsolation};
use systemprompt_engine::store::Store;
use systemprompt_identifiers::{CallId, ContextId};
use systemprompt_models::session::NewSession;

use super::{
    ceiling, engine_over, every_session, idle, instance, isolation, on, policies, repository,
    writing,
};
use crate::run::support::Scripted;

fn scripted() -> std::sync::Arc<Scripted> {
    std::sync::Arc::new(Scripted::with(Vec::new()))
}

#[tokio::test]
async fn a_fork_of_a_writer_gets_its_own_copy_and_no_slot() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let source = harness
        .engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();

    let fork = harness.engine.fork(&source.id, None).await.unwrap();

    let SessionIsolation::WorkingCopy { path, branch, .. } = isolation(&fork) else {
        panic!("the fork shares its source's checkout: {:?}", fork.metadata);
    };
    assert_eq!(fork.directory, path);
    assert_eq!(branch, format!("session/{}", fork.id));
    assert!(!fork.metadata.contains_key("writes_in"));
}

#[tokio::test]
async fn a_fork_of_a_session_in_its_own_copy_starts_from_the_repository() {
    let harness = idle();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let policies = policies();
    let linux = on(HostPlatform::Linux, &policies);
    harness.engine.start(writing(&root, linux)).await.unwrap();
    let isolated = harness.engine.start(writing(&root, linux)).await.unwrap();
    let SessionIsolation::WorkingCopy {
        path: source_copy, ..
    } = isolation(&isolated)
    else {
        panic!("the second writer was not isolated");
    };

    let fork = harness.engine.fork(&isolated.id, None).await.unwrap();

    let SessionIsolation::WorkingCopy { path, .. } = isolation(&fork) else {
        panic!("the fork shares a checkout: {:?}", fork.metadata);
    };
    assert_ne!(path, source_copy);
    assert!(!fork.directory.starts_with(&source_copy));
    assert!(
        harness
            .engine
            .remove_working_copy(
                &isolated.id,
                systemprompt_engine::workspace::isolation::Cleanup::Confirmed
            )
            .await
            .unwrap()
    );
    assert!(
        fork.directory.exists(),
        "removing the source removed the fork's copy"
    );
}

#[tokio::test]
async fn a_fork_has_a_new_sandbox_context_and_none_of_the_grants() {
    let data = tempfile::tempdir().unwrap();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let store = Store::open_in_memory().unwrap();
    let engine = engine_over(&store, data.path(), scripted());
    let project = store.ensure_project(&root, "repo").unwrap();
    let mut new = NewSession::new(project.id, &root);
    let context = ContextId::generate();
    let grant = WidenPolicyRequest {
        context_id: context.clone(),
        call_id: CallId::new("call_1"),
        widening: PolicyWidening::Path {
            path: AbsolutePath::try_new(root.ancestors().last().unwrap().to_path_buf()).unwrap(),
            access: PathAccess::Write,
        },
    };
    let record = json!({
        "context_id": context,
        "initial": SandboxPolicy::preset(
            SandboxPreset::Workspace,
            AbsolutePath::try_new(root.clone()).unwrap(),
            instance(),
        ),
        "ceiling": ceiling(vec![root.ancestors().last().unwrap().to_path_buf()]),
        "granted": [grant],
    });
    new.metadata.insert("mode".to_owned(), json!("sandboxed"));
    new.metadata.insert("sandbox".to_owned(), record);
    let source = store.create_session(new).unwrap();

    let fork = engine.fork(&source.id, None).await.unwrap();

    assert_eq!(fork.metadata.get("mode"), Some(&json!("sandboxed")));
    let copy = &fork.metadata["sandbox"];
    assert_ne!(copy["context_id"], json!(context));
    assert_eq!(copy["granted"], json!([]));
}

#[tokio::test]
async fn a_confined_fork_that_needs_its_own_copy_is_refused_and_makes_no_session() {
    let data = tempfile::tempdir().unwrap();
    let repo = repository();
    let root = systemprompt_engine::environment::host::settle(repo.path());
    let store = Store::open_in_memory().unwrap();
    let engine = engine_over(&store, data.path(), scripted());
    let policies = policies();
    engine
        .start(writing(&root, on(HostPlatform::Linux, &policies)))
        .await
        .unwrap();
    let project = store.ensure_project(&root, "repo").unwrap();
    let mut new = NewSession::new(project.id, &root);
    new.metadata.insert("mode".to_owned(), json!("sandboxed"));
    new.metadata.insert("writes".to_owned(), json!(true));
    let source = store.create_session(new).unwrap();
    let before = every_session(&store).len();

    let error = engine.fork(&source.id, None).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::Unconfined {
                reason: ConfinementRefused::WorkingCopy,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(every_session(&store).len(), before);
}
