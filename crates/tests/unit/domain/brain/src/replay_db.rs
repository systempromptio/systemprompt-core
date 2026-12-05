//! DB-backed: the analysis aggregates, the stored replay report a proposal
//! reads back, and an empty dry run, each against a disposable database with
//! the brain schema.

use std::sync::Arc;

use chrono::{Duration, Utc};
use systemprompt_brain::analyses::AnalysisRepository;
use systemprompt_brain::pipeline::PipelineSeams;
use systemprompt_brain::replay::{DryRun, ReplayScope, ReplayService};
use systemprompt_brain::repository::{BrainRepositories, ProposalRepository};
use systemprompt_events::services::durable::OutboxConsumer;
use systemprompt_extension::brain::{AnalysisWindow, BrainModelClient, BrainModelError};
use systemprompt_identifiers::{BrainProposalId, PipelineVersion, UserId};
use systemprompt_manifest::profile::BrainProfile;
use systemprompt_models::brain::{
    BloatAction, BloatDiff, BrainDocs, BrainModelRequest, BrainModelResponse, ChangeDelta,
    OverlayEffect, ProposalBody, ProposalDraft, ProposalReplayReport, ProposalStatus, ReplayReport,
    SynonymsDoc,
};
use systemprompt_test_fixtures::DisposableDb;

struct UnavailableModel;

#[async_trait::async_trait]
impl BrainModelClient for UnavailableModel {
    async fn complete(
        &self,
        _request: BrainModelRequest,
    ) -> Result<BrainModelResponse, BrainModelError> {
        Err(BrainModelError::Unavailable)
    }
}

fn last_day() -> AnalysisWindow {
    let until = Utc::now();
    AnalysisWindow {
        since: until - Duration::days(1),
        until,
    }
}

#[tokio::test]
async fn aggregates_over_an_empty_store_are_empty() {
    let db = DisposableDb::with_schema("brain_analyses").await;
    let pool = db.test_pool().await;
    let store = AnalysisRepository::new(pool.pool());
    assert!(
        store
            .kind_usage(last_day())
            .await
            .expect("usage")
            .is_empty()
    );
    assert!(
        store
            .workflow_kind_usage(last_day())
            .await
            .expect("workflow usage")
            .is_empty()
    );
    assert!(
        store
            .project_recalls(last_day())
            .await
            .expect("recalls")
            .is_empty()
    );
    db.drop_now().await;
}

fn version() -> PipelineVersion {
    PipelineVersion::try_new("0123456789abcdef").expect("version")
}

fn report_for(id: &BrainProposalId) -> ProposalReplayReport {
    let window = last_day();
    let baseline = ReplayReport::new(version());
    let proposed =
        ReplayReport::new(PipelineVersion::try_new("fedcba9876543210").expect("version"));
    ProposalReplayReport {
        proposal_id: id.clone(),
        since: window.since,
        until: window.until,
        baseline_version: baseline.pipeline_version.clone(),
        proposed_version: proposed.pipeline_version.clone(),
        capture_visible: true,
        effect: OverlayEffect::RetireKind {
            kind: crate::fixtures::kind("a"),
        },
        delta: ChangeDelta::between(&baseline, &proposed),
        baseline,
        proposed,
        replayed_at: Utc::now(),
        replayed_by: UserId::new("replayer"),
    }
}

#[tokio::test]
async fn a_stored_replay_report_reads_back_with_its_proposal_and_a_missing_one_is_none() {
    let db = DisposableDb::with_schema("brain_replay_attach").await;
    let pool = db.test_pool().await;
    let repos = BrainRepositories::new(&pool);
    let draft = ProposalDraft {
        summary: "s".to_owned(),
        body: ProposalBody::Bloat(BloatDiff {
            kind: crate::fixtures::kind("a"),
            facts: 60,
            injections: 0,
            action: BloatAction::RetireKind,
        }),
    };
    let id = ProposalRepository::insert(repos.write_pool(), &draft)
        .await
        .expect("insert");
    let unreplayed = repos
        .proposals
        .replay_of(&id)
        .await
        .expect("read")
        .expect("the proposal exists");
    assert_eq!(unreplayed.status, ProposalStatus::Open);
    assert_eq!(unreplayed.body, draft.body);
    assert_eq!(unreplayed.report, None);

    let report = report_for(&id);
    assert!(
        ProposalRepository::attach_replay(repos.write_pool(), &id, &report)
            .await
            .expect("attach")
    );
    let replayed = repos
        .proposals
        .replay_of(&id)
        .await
        .expect("read")
        .expect("the proposal exists");
    assert_eq!(replayed.report, Some(report.clone()));

    let missing = BrainProposalId::generate();
    assert!(
        !ProposalRepository::attach_replay(repos.write_pool(), &missing, &report_for(&missing))
            .await
            .expect("attach missing")
    );
    assert_eq!(
        repos.proposals.replay_of(&missing).await.expect("read"),
        None
    );
    db.drop_now().await;
}

#[tokio::test]
async fn a_dry_run_over_an_empty_window_reports_nothing_and_keeps_nothing() {
    let db = DisposableDb::with_schema("brain_replay_run").await;
    let pool = db.test_pool().await;
    let repos = Arc::new(BrainRepositories::new(&pool));
    let outbox = OutboxConsumer::new(repos.write_pool().clone());
    let service = ReplayService::new(
        Arc::clone(&repos),
        outbox,
        PipelineSeams::default(),
        BrainProfile::default(),
    );
    let run = DryRun {
        window: last_day(),
        scope: ReplayScope::Installation,
        docs: BrainDocs::default(),
        synonyms: SynonymsDoc::default(),
        version: version(),
        event_cap: None,
    };
    let report = service
        .dry_run(run, Arc::new(UnavailableModel))
        .await
        .expect("dry run");
    assert_eq!(report.events, 0);
    assert_eq!(report.would_create, 0);
    assert_eq!(report.tokens, 0);
    assert!(!report.truncated);
    db.drop_now().await;
}
