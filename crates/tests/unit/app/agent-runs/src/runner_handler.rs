use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_agent_runs::credentials::RunCredentialService;
use systemprompt_agent_runs::repository::{AgentRunRow, NewAgentRun, RunCredentialRepositories};
use systemprompt_agent_runs::runner::{AgentRunHandler, AgentRunnerConfig};
use systemprompt_agent_runs::service::{ClaimedRun, RunHandler};
use systemprompt_agent_runs::{HarnessRef, RunRequest};
use systemprompt_extension::revision_bundles::{
    DynRevisionBundleSource, RevisionBundleLoadError, RevisionBundleSource,
};
use systemprompt_identifiers::{AgentRunId, ResourceRevisionId, UserId};
use systemprompt_models::managed::RevisionBundle;
use systemprompt_test_fixtures::test_db_pool;
use tokio_util::sync::CancellationToken;

use crate::execute_support::ShHost;
use crate::harness::{bundle, harness_ref};
use crate::repository::{Fixture, fixture, request};

pub(crate) enum Source {
    Bundle(RevisionBundle),
    Fails,
}

#[async_trait]
impl RevisionBundleSource for Source {
    async fn revision_bundle(
        &self,
        _owner: &UserId,
        _revision: &ResourceRevisionId,
    ) -> Result<RevisionBundle, RevisionBundleLoadError> {
        match self {
            Self::Bundle(bundle) => Ok(bundle.clone()),
            Self::Fails => Err(RevisionBundleLoadError(
                "the fixture source refuses every revision".into(),
            )),
        }
    }
}

pub(crate) struct Rig {
    pub(crate) f: Fixture,
    pub(crate) data: tempfile::TempDir,
    pub(crate) workspace: tempfile::TempDir,
}

pub(crate) async fn rig() -> Rig {
    Rig {
        f: fixture().await,
        data: tempfile::tempdir().unwrap(),
        workspace: tempfile::tempdir().unwrap(),
    }
}

pub(crate) async fn handler(r: &Rig, script: &str, source: Option<Source>) -> AgentRunHandler {
    let pool = test_db_pool().await;
    let config = AgentRunnerConfig::new("http://127.0.0.1:9", "https://issuer.test", r.data.path());
    let handler = AgentRunHandler::new(
        RunCredentialService::new(
            RunCredentialRepositories::new(
                &pool,
                systemprompt_test_fixtures::oauth_fixture_repository(&pool),
            ),
            systemprompt_users::ApiKeyLifetime::unbounded(),
            systemprompt_test_fixtures::test_token_authority("https://issuer.test"),
            &systemprompt_test_fixtures::test_config(),
        ),
        config,
    )
    .with_host(Arc::new(ShHost {
        script: script.to_owned(),
        keep: &[],
    }));
    match source {
        Some(source) => handler.with_harness_source(Arc::new(source) as DynRevisionBundleSource),
        None => handler,
    }
}

pub(crate) async fn claim(r: &Rig, harness: Option<HarnessRef>) -> ClaimedRun {
    let id = AgentRunId::generate();
    let request = RunRequest {
        workspace: r.workspace.path().to_path_buf(),
        harness,
        ..request()
    };
    r.f.repo
        .insert_run(NewAgentRun {
            id: &id,
            origin: &r.f.origin,
            origin_id: "origin-handler",
            user_id: &r.f.user_id,
            request: &request,
            not_before: None,
            task_id: None,
            context_id: None,
        })
        .await
        .expect("insert run");
    let claimed =
        r.f.repo
            .claim_queued(&r.f.origin_kind, "handler-test", Duration::from_secs(90))
            .await
            .expect("claim")
            .expect("claimed row");
    assert_eq!(claimed.row.id, id);
    ClaimedRun::new(claimed, r.f.repo.clone(), &CancellationToken::new(), 3)
}

async fn finished(r: &Rig, id: &AgentRunId) -> AgentRunRow {
    let row = r.f.repo.find_run(id).await.expect("find").expect("row");
    assert!(row.finished_at.is_some(), "run {id} not finished");
    row
}

#[tokio::test]
async fn a_run_cancelled_before_start_finishes_without_executing() {
    let r = rig().await;
    let claimed = claim(&r, None).await;
    let id = claimed.row.id.clone();
    r.f.repo.update_cancel_requested(&id).await.expect("cancel");

    handler(&r, "touch spawned", None)
        .await
        .run(claimed)
        .await
        .expect("run");

    let row = finished(&r, &id).await;
    assert_eq!(row.status, systemprompt_agent_runs::RunStatus::Cancelled);
    assert_eq!(row.error.as_deref(), Some("cancelled before start"));
    assert!(!r.workspace.path().join("spawned").exists());
}

#[tokio::test]
async fn a_harness_without_a_source_is_unavailable() {
    let r = rig().await;
    let bundle = bundle();
    let claimed = claim(&r, Some(harness_ref(&bundle))).await;
    let id = claimed.row.id.clone();

    handler(&r, "echo ran", None)
        .await
        .run(claimed)
        .await
        .expect("run");

    let row = finished(&r, &id).await;
    assert_eq!(row.status, systemprompt_agent_runs::RunStatus::Failed);
    assert_eq!(
        row.error_class,
        Some(systemprompt_agent_runs::ErrorClass::HarnessUnavailable)
    );
    assert_eq!(
        row.error.as_deref(),
        Some("no harness source is configured for this runner")
    );
    assert_eq!(row.harness_digest, None);
}

#[tokio::test]
async fn a_harness_that_fails_to_load_is_unavailable() {
    let r = rig().await;
    let bundle = bundle();
    let claimed = claim(&r, Some(harness_ref(&bundle))).await;
    let id = claimed.row.id.clone();

    handler(&r, "echo ran", Some(Source::Fails))
        .await
        .run(claimed)
        .await
        .expect("run");

    let row = finished(&r, &id).await;
    assert_eq!(
        row.error_class,
        Some(systemprompt_agent_runs::ErrorClass::HarnessUnavailable)
    );
    assert_eq!(
        row.error.as_deref(),
        Some(
            "harness revision could not be loaded: the managed revision bundle could not be \
             loaded: the fixture source refuses every revision: the fixture source refuses \
             every revision"
        )
    );
}

#[tokio::test]
async fn a_loaded_harness_records_its_digest_and_runs() {
    let r = rig().await;
    let bundle = bundle();
    let harness = harness_ref(&bundle);
    let digest = harness.bundle_digest.as_str().to_owned();
    let claimed = claim(&r, Some(harness)).await;
    let id = claimed.row.id.clone();

    handler(&r, "true", Some(Source::Bundle(bundle)))
        .await
        .run(claimed)
        .await
        .expect("run");

    let row = finished(&r, &id).await;
    assert_eq!(row.status, systemprompt_agent_runs::RunStatus::Succeeded);
    assert_eq!(row.harness_digest.as_deref(), Some(digest.as_str()));
    assert!(r.workspace.path().join("AGENTS.md").exists());
}

#[tokio::test]
async fn an_undecodable_request_finishes_as_host_crashed() {
    let r = rig().await;
    let mut claimed = claim(&r, None).await;
    let id = claimed.row.id.clone();
    claimed.row.request = serde_json::json!({ "not": "a request" });

    handler(&r, "echo ran", None)
        .await
        .run(claimed)
        .await
        .expect("run");

    let row = finished(&r, &id).await;
    assert_eq!(row.status, systemprompt_agent_runs::RunStatus::Failed);
    assert_eq!(
        row.error_class,
        Some(systemprompt_agent_runs::ErrorClass::HostCrashed)
    );
    assert!(row.error.is_some());
}

#[tokio::test]
async fn a_cancel_requested_mid_run_stops_the_host() {
    let r = rig().await;
    let claimed = claim(&r, None).await;
    let id = claimed.row.id.clone();
    let repo = r.f.repo.clone();
    let cancel_id = id.clone();
    let canceller = tokio::spawn(async move {
        while repo
            .find_run(&cancel_id)
            .await
            .expect("find")
            .expect("row")
            .started_at
            .is_none()
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        repo.update_cancel_requested(&cancel_id)
            .await
            .expect("cancel");
    });

    tokio::time::timeout(
        Duration::from_secs(30),
        handler(&r, "echo up; sleep 60", None).await.run(claimed),
    )
    .await
    .expect("run stopped")
    .expect("run");
    canceller.await.expect("canceller");

    let row = finished(&r, &id).await;
    assert_eq!(row.status, systemprompt_agent_runs::RunStatus::Cancelled);
    assert!(row.duration_ms.is_some_and(|d| d < 20_000));
}
