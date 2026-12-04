//! Availability and confinement: what refuses a start or a turn before any
//! tool can run.

use std::sync::Arc;

use serde_json::json;
use systemprompt_engine::environment::availability::{AdministratorModePolicy, HostPlatform};
use systemprompt_engine::environment::{
    AbsolutePath, ExecutionMode, ModeUnavailable, SandboxPolicy, SandboxPreset,
};
use systemprompt_engine::run::{ConfinementRefused, EngineError, ErrorKind, ProcessConfinement};
use systemprompt_engine::store::Change;
use systemprompt_identifiers::ContextId;
use systemprompt_models::session::run::Delivery;

use super::{Policies, ceiling, every_session, idle, instance, on, policies, request, settings};
use crate::run::support::{Scripted, TestGovernor, harness, prompt, text_reply, titled_session};

#[tokio::test]
async fn an_unavailable_mode_is_refused_with_its_reason_and_no_session_is_made() {
    let harness = idle();
    let policies = policies();
    let mut sandboxed = request(
        &harness.project,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Windows, &policies),
    );
    sandboxed.sandbox = Some(settings(Vec::new()));

    let error = harness.engine.start(sandboxed).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::ModeUnavailable {
                mode: ExecutionMode::Sandboxed,
                reason: ModeUnavailable::NoSandboxBackend,
            }
        ),
        "{error:?}"
    );
    assert_eq!(error.kind(), ErrorKind::Unavailable);
    let remote = request(
        &harness.project,
        ExecutionMode::Remote,
        on(HostPlatform::Linux, &policies),
    );
    let error = harness.engine.start(remote).await.unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::ModeUnavailable {
                reason: ModeUnavailable::NotEnabledOnThisInstance,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(every_session(harness.engine.store()).is_empty());
}

#[tokio::test]
async fn a_forbidden_mode_is_not_replaced_by_one_that_is_available() {
    let harness = idle();
    let policies = Policies {
        administrator: AdministratorModePolicy {
            forbidden: [ExecutionMode::Unrestricted].into_iter().collect(),
        },
        ..policies()
    };
    let unrestricted = request(
        &harness.project,
        ExecutionMode::Unrestricted,
        on(HostPlatform::Linux, &policies),
    );

    let error = harness.engine.start(unrestricted).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::ModeUnavailable {
                mode: ExecutionMode::Unrestricted,
                reason: ModeUnavailable::DisabledByAdministrator,
            }
        ),
        "{error:?}"
    );
    assert!(every_session(harness.engine.store()).is_empty());
}

#[tokio::test]
async fn a_confined_mode_without_sandbox_settings_is_refused() {
    let harness = idle();
    let policies = policies();
    let sandboxed = request(
        &harness.project,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Linux, &policies),
    );

    let error = harness.engine.start(sandboxed).await.unwrap_err();

    assert!(
        matches!(error, EngineError::NoSandboxSettings { .. }),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_sandboxed_start_in_an_unconfined_process_is_refused_and_makes_no_session() {
    let harness = idle();
    let policies = policies();
    let mut sandboxed = request(
        &harness.project,
        ExecutionMode::Sandboxed,
        on(HostPlatform::Linux, &policies),
    );
    sandboxed.sandbox = Some(settings(Vec::new()));

    let error = harness.engine.start(sandboxed).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::Unconfined {
                mode: ExecutionMode::Sandboxed,
                reason: ConfinementRefused::ProcessNotConfined,
            }
        ),
        "{error:?}"
    );
    assert_eq!(error.kind(), ErrorKind::Unavailable);
    assert!(every_session(harness.engine.store()).is_empty());
}

#[tokio::test]
async fn an_unconfined_process_cannot_state_a_confinement() {
    let harness = idle();
    let policy = SandboxPolicy::preset(
        SandboxPreset::Workspace,
        AbsolutePath::try_new(harness.project.clone()).unwrap(),
        instance(),
    );

    let error = harness
        .engine
        .confine(ProcessConfinement {
            context_id: ContextId::generate(),
            initial: policy,
            ceiling: ceiling(Vec::new()),
            granted: Vec::new(),
        })
        .unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::Unconfined {
                reason: ConfinementRefused::ProcessNotConfined,
                ..
            }
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_remote_start_is_refused_locally_and_makes_no_session() {
    let harness = idle();
    let policies = policies();
    let mut availability = on(HostPlatform::Linux, &policies);
    availability.remote_enabled = true;
    let mut remote = request(&harness.project, ExecutionMode::Remote, availability);
    remote.sandbox = Some(settings(Vec::new()));

    let error = harness.engine.start(remote).await.unwrap_err();

    assert!(
        matches!(
            error,
            EngineError::Unconfined {
                mode: ExecutionMode::Remote,
                reason: ConfinementRefused::RemoteRole,
            }
        ),
        "{error:?}"
    );
    assert!(every_session(harness.engine.store()).is_empty());
}

#[tokio::test]
async fn a_started_session_is_created_with_its_mode_already_recorded() {
    let harness = idle();
    let mut changes = harness.engine.store().subscribe();
    let policies = policies();
    let start = request(
        &harness.project,
        ExecutionMode::Unrestricted,
        on(HostPlatform::Linux, &policies),
    );

    let session = harness.engine.start(start).await.unwrap();

    let created = loop {
        if let Change::SessionCreated(created) = changes.try_recv().unwrap() {
            break created;
        }
    };
    assert_eq!(created.id, session.id);
    assert_eq!(created.metadata.get("mode"), Some(&json!("unrestricted")));
    assert_eq!(created.metadata["isolation"]["kind"], "none");
}

async fn refused_turn(metadata: &[(&str, serde_json::Value)]) -> (EngineError, usize) {
    let transport = Arc::new(Scripted::with(vec![(200, text_reply("ran"))]));
    let harness = harness(Arc::new(TestGovernor::default()), Arc::clone(&transport));
    let id = titled_session(&harness).await;
    harness
        .engine
        .store()
        .update_session(&id, |session| {
            for (key, value) in metadata {
                session.metadata.insert((*key).to_owned(), value.clone());
            }
        })
        .unwrap();
    let error = harness
        .engine
        .prompt(prompt(&harness, &id, "Run", Delivery::Steer))
        .await
        .unwrap_err();
    (error, transport.requests().len())
}

#[tokio::test]
async fn a_recorded_sandboxed_session_runs_no_turn_in_an_unconfined_process() {
    let (error, requests) = refused_turn(&[("mode", json!("sandboxed"))]).await;

    assert!(
        matches!(
            error,
            EngineError::Unconfined {
                mode: ExecutionMode::Sandboxed,
                reason: ConfinementRefused::ProcessNotConfined,
            }
        ),
        "{error:?}"
    );
    assert_eq!(requests, 0);
    let (error, requests) = refused_turn(&[("mode", json!("remote"))]).await;
    assert!(
        matches!(
            error,
            EngineError::Unconfined {
                reason: ConfinementRefused::RemoteRole,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(requests, 0);
}

#[tokio::test]
async fn a_session_marked_refused_at_start_runs_no_turn() {
    let (error, requests) = refused_turn(&[
        ("mode", json!("unrestricted")),
        ("refused", json!("its working copy could not be made")),
    ])
    .await;

    assert!(
        matches!(error, EngineError::UnreadableRecord { .. }),
        "{error:?}"
    );
    assert_eq!(requests, 0);
}
