//! The reports of a proposal replay: one [`ReplayReport`] per dry run, and
//! the [`ProposalReplayReport`] that sets the run on the live declarations
//! beside the run with the proposal applied.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{BrainProposalId, FactKindId, PipelineVersion, UserId, WorkflowId};

/// How one replayed fact compares with the stored fact of its identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayChange {
    Create,
    Revise,
    Dispute,
    Unchanged,
}

/// What a replay would do to one kind's facts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeCounts {
    pub create: u64,
    pub revise: u64,
    pub dispute: u64,
    pub unchanged: u64,
}

impl ChangeCounts {
    pub const fn record(&mut self, change: ReplayChange) {
        match change {
            ReplayChange::Create => self.create += 1,
            ReplayChange::Revise => self.revise += 1,
            ReplayChange::Dispute => self.dispute += 1,
            ReplayChange::Unchanged => self.unchanged += 1,
        }
    }
}

/// One dry run of the capture pipeline over past events.
///
/// The events processed again under a pipeline version and what each fact
/// write would have changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayReport {
    pub pipeline_version: PipelineVersion,
    pub events: u64,
    pub failed: u64,
    pub undecodable: u64,
    pub truncated: bool,
    pub would_create: u64,
    pub would_revise: u64,
    pub would_dispute: u64,
    pub unchanged: u64,
    pub tokens: u64,
    pub per_kind: BTreeMap<FactKindId, ChangeCounts>,
}

impl ReplayReport {
    #[must_use]
    pub const fn new(pipeline_version: PipelineVersion) -> Self {
        Self {
            pipeline_version,
            events: 0,
            failed: 0,
            undecodable: 0,
            truncated: false,
            would_create: 0,
            would_revise: 0,
            would_dispute: 0,
            unchanged: 0,
            tokens: 0,
            per_kind: BTreeMap::new(),
        }
    }
}

/// Per change, the proposed run's count minus the baseline run's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountDelta {
    pub create: i64,
    pub revise: i64,
    pub dispute: i64,
    pub unchanged: i64,
}

/// The proposed run minus the baseline run, per field and per kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeDelta {
    pub events: i64,
    pub failed: i64,
    pub would_create: i64,
    pub would_revise: i64,
    pub would_dispute: i64,
    pub unchanged: i64,
    pub tokens: i64,
    pub per_kind: BTreeMap<FactKindId, CountDelta>,
}

impl ChangeDelta {
    #[must_use]
    pub fn between(baseline: &ReplayReport, proposed: &ReplayReport) -> Self {
        let empty = ChangeCounts::default();
        let per_kind = baseline
            .per_kind
            .keys()
            .chain(proposed.per_kind.keys())
            .map(|kind| {
                let before = baseline.per_kind.get(kind).unwrap_or(&empty);
                let after = proposed.per_kind.get(kind).unwrap_or(&empty);
                (
                    kind.clone(),
                    CountDelta {
                        create: signed(after.create, before.create),
                        revise: signed(after.revise, before.revise),
                        dispute: signed(after.dispute, before.dispute),
                        unchanged: signed(after.unchanged, before.unchanged),
                    },
                )
            })
            .collect();
        Self {
            events: signed(proposed.events, baseline.events),
            failed: signed(proposed.failed, baseline.failed),
            would_create: signed(proposed.would_create, baseline.would_create),
            would_revise: signed(proposed.would_revise, baseline.would_revise),
            would_dispute: signed(proposed.would_dispute, baseline.would_dispute),
            unchanged: signed(proposed.unchanged, baseline.unchanged),
            tokens: signed(proposed.tokens, baseline.tokens),
            per_kind,
        }
    }
}

fn signed(after: u64, before: u64) -> i64 {
    if after >= before {
        i64::try_from(after - before).unwrap_or(i64::MAX)
    } else {
        i64::try_from(before - after).map_or(i64::MIN, |gap| -gap)
    }
}

/// One importance weight as the proposal changes it.
///
/// A workflow weight is applied at recall, so a capture replay cannot see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeightEffect {
    pub workflow: Option<WorkflowId>,
    pub kind: FactKindId,
    pub from: f64,
    pub to: f64,
    pub capture_visible: bool,
}

/// What applying a proposal changed in the declarations a replay ran on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "overlay", rename_all = "snake_case")]
pub enum OverlayEffect {
    RetireKind { kind: FactKindId },
    Reweight { adjustments: Vec<WeightEffect> },
}

impl OverlayEffect {
    #[must_use]
    pub fn capture_visible(&self) -> bool {
        match self {
            Self::RetireKind { .. } => true,
            Self::Reweight { adjustments } => adjustments.iter().any(|a| a.capture_visible),
        }
    }
}

/// The key a stored replay is reused under.
///
/// The same proposal, window and live pipeline version replay to the same
/// report without running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayKey {
    pub proposal_id: BrainProposalId,
    pub since: DateTime<Utc>,
    pub until: DateTime<Utc>,
    pub baseline_version: PipelineVersion,
}

/// A proposal's replay and its difference from the live baseline.
///
/// The window run on the live declarations and again with the proposal
/// applied, and the difference. `capture_visible` is false when every
/// change the proposal makes acts only at recall, so the delta is zero by
/// construction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalReplayReport {
    pub proposal_id: BrainProposalId,
    pub since: DateTime<Utc>,
    pub until: DateTime<Utc>,
    pub baseline_version: PipelineVersion,
    pub proposed_version: PipelineVersion,
    pub capture_visible: bool,
    pub effect: OverlayEffect,
    pub baseline: ReplayReport,
    pub proposed: ReplayReport,
    pub delta: ChangeDelta,
    pub replayed_at: DateTime<Utc>,
    pub replayed_by: UserId,
}

impl ProposalReplayReport {
    #[must_use]
    pub fn key(&self) -> ReplayKey {
        ReplayKey {
            proposal_id: self.proposal_id.clone(),
            since: self.since,
            until: self.until,
            baseline_version: self.baseline_version.clone(),
        }
    }
}
