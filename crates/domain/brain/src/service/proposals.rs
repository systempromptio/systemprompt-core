//! Proposals drafted by analyses: listed for review, replayed, and approved
//! or rejected by an admin. Deciding a proposal only records the decision.
//!
//! A replay runs only on an open proposal whose change has an overlay. It
//! runs the window on the live declarations and on the declarations with the
//! proposal applied, and stores both reports and their difference on the
//! proposal. A stored report whose proposal, window and live pipeline
//! version match is returned without running again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::Utc;
use systemprompt_extension::brain::AnalysisWindow;
use systemprompt_identifiers::{BrainProposalId, PipelineVersion};
use systemprompt_models::brain::{
    BrainProposal, ChangeDelta, OverlayEffect, ProposalBody, ProposalReplayReport, ProposalStatus,
    ReplayKey,
};

use super::{BrainCaller, BrainService, authority};
use crate::error::{BrainError, BrainResult, UnreplayableReason};
use crate::pipeline::context::prompt_versions;
use crate::plane::{DeclaredBrain, PlaneRows, current_pipeline_version, load_declared_state};
use crate::replay::{DryRun, ProposalReplay, ReplayScope, overlay};
use crate::repository::ProposalRepository;
use crate::version::pipeline_version;

struct LiveDeclarations {
    loaded: DeclaredBrain,
    rows: DeclaredBrain,
    version: PipelineVersion,
}

struct ReplayPair<'a> {
    id: &'a BrainProposalId,
    body: &'a ProposalBody,
    live: &'a LiveDeclarations,
    proposed_rows: DeclaredBrain,
    effect: OverlayEffect,
    window: AnalysisWindow,
}

impl BrainService {
    pub async fn proposals(
        &self,
        caller: &BrainCaller,
        limit: i64,
    ) -> BrainResult<Vec<BrainProposal>> {
        authority::may_decide_proposals(caller)?;
        Ok(self.repos.proposals.list_open(limit).await?)
    }

    pub async fn approve_proposal(
        &self,
        caller: &BrainCaller,
        id: &BrainProposalId,
    ) -> BrainResult<()> {
        self.decide(caller, id, ProposalStatus::Approved).await
    }

    pub async fn reject_proposal(
        &self,
        caller: &BrainCaller,
        id: &BrainProposalId,
    ) -> BrainResult<()> {
        self.decide(caller, id, ProposalStatus::Rejected).await
    }

    pub async fn replay_proposal(
        &self,
        caller: &BrainCaller,
        id: &BrainProposalId,
        window: AnalysisWindow,
    ) -> BrainResult<ProposalReplayReport> {
        authority::may_decide_proposals(caller)?;
        let Some(replay) = self.replay.get() else {
            return Err(BrainError::ReplayUnavailable);
        };
        let stored = self
            .repos
            .proposals
            .replay_of(id)
            .await?
            .ok_or_else(|| BrainError::ProposalNotFound(id.clone()))?;
        if stored.status != ProposalStatus::Open {
            return Err(unreplayable(id, UnreplayableReason::NotOpen(stored.status)));
        }
        let live = self.live_declarations().await?;
        let key = ReplayKey {
            proposal_id: id.clone(),
            since: window.since,
            until: window.until,
            baseline_version: live.version.clone(),
        };
        let mut proposed_rows = live.rows.clone();
        let effect =
            overlay(&stored.body, &mut proposed_rows).map_err(|reason| unreplayable(id, reason))?;
        if let Some(report) = stored.report.filter(|report| report.key() == key) {
            record(&report, caller, true);
            return Ok(report);
        }
        let pair = ReplayPair {
            id,
            body: &stored.body,
            live: &live,
            proposed_rows,
            effect,
            window,
        };
        let report = run_pair(replay, caller, pair).await?;
        if !ProposalRepository::attach_replay(self.repos.write_pool(), id, &report).await? {
            return Err(BrainError::ProposalNotFound(id.clone()));
        }
        record(&report, caller, false);
        Ok(report)
    }

    async fn live_declarations(&self) -> BrainResult<LiveDeclarations> {
        let mut conn = self.repos.write_pool().acquire().await?;
        let loaded = load_declared_state(&mut conn).await?;
        let rows = DeclaredBrain::from_rows(&PlaneRows::read(&mut conn).await?)?;
        let version = current_pipeline_version(&mut conn, prompt_versions(&loaded.kinds)).await?;
        Ok(LiveDeclarations {
            loaded,
            rows,
            version,
        })
    }

    async fn decide(
        &self,
        caller: &BrainCaller,
        id: &BrainProposalId,
        status: ProposalStatus,
    ) -> BrainResult<()> {
        authority::may_decide_proposals(caller)?;
        if !ProposalRepository::decide(self.repos.write_pool(), id, status, &caller.user_id).await?
        {
            if !ProposalRepository::exists(self.repos.write_pool(), id).await? {
                return Err(BrainError::ProposalNotFound(id.clone()));
            }
            return Err(BrainError::Forbidden {
                reason: "the proposal is not open".to_owned(),
            });
        }
        tracing::info!(proposal_id = %id, actor = %caller.user_id, ?status, "Brain proposal decided");
        Ok(())
    }
}

async fn run_pair(
    replay: &ProposalReplay,
    caller: &BrainCaller,
    pair: ReplayPair<'_>,
) -> BrainResult<ProposalReplayReport> {
    let ReplayPair {
        id,
        body,
        live,
        proposed_rows,
        effect,
        window,
    } = pair;
    let proposed_version = pipeline_version(
        proposed_rows.declared_hash()?,
        prompt_versions(&proposed_rows.kinds),
    );
    let proposed = DeclaredBrain {
        interests: live.loaded.interests.clone(),
        ..proposed_rows
    };
    let scope = ReplayScope::of(body);
    let baseline = replay
        .service
        .dry_run(
            plan(window, scope, &live.loaded, live.version.clone(), None),
            Arc::clone(&replay.model),
        )
        .await?;
    let cap = baseline.truncated.then_some(baseline.events);
    let changed = replay
        .service
        .dry_run(
            plan(window, scope, &proposed, proposed_version.clone(), cap),
            Arc::clone(&replay.model),
        )
        .await?;
    Ok(ProposalReplayReport {
        proposal_id: id.clone(),
        since: window.since,
        until: window.until,
        baseline_version: live.version.clone(),
        proposed_version,
        capture_visible: effect.capture_visible(),
        effect,
        delta: ChangeDelta::between(&baseline, &changed),
        baseline,
        proposed: changed,
        replayed_at: Utc::now(),
        replayed_by: caller.user_id.clone(),
    })
}

fn plan(
    window: AnalysisWindow,
    scope: ReplayScope,
    declared: &DeclaredBrain,
    version: PipelineVersion,
    event_cap: Option<u64>,
) -> DryRun {
    DryRun {
        window,
        scope,
        docs: declared.docs(),
        synonyms: declared.synonyms.clone().unwrap_or_default(),
        version,
        event_cap,
    }
}

fn unreplayable(id: &BrainProposalId, reason: UnreplayableReason) -> BrainError {
    BrainError::ProposalUnreplayable {
        id: id.clone(),
        reason,
    }
}

fn record(report: &ProposalReplayReport, caller: &BrainCaller, cached: bool) {
    tracing::info!(
        proposal_id = %report.proposal_id,
        actor = %caller.user_id,
        baseline_version = %report.baseline_version,
        proposed_version = %report.proposed_version,
        events = report.baseline.events,
        tokens = report.baseline.tokens + report.proposed.tokens,
        capture_visible = report.capture_visible,
        cached,
        "Brain proposal replayed"
    );
}
