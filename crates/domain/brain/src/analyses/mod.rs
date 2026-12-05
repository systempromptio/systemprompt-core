//! Analyses over measured history that draft `brain_proposals`; nothing an
//! analysis drafts applies itself.
//!
//! The core analyses are [`BloatAnalysis`] (live facts per kind against
//! injections), [`RelevanceAnalysis`] (injections against citations per
//! workflow and kind) and [`CoverageAnalysis`] (recalls that injected
//! nothing, per project); extensions add their own through the
//! `BrainAnalysis` seam. [`crate::jobs::BrainAnalysisJob`] runs them daily
//! and stores each draft unless an open proposal from the same analysis
//! already carries the same body.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bloat;
pub mod coverage;
pub mod relevance;
pub mod store;

pub use bloat::{BloatAnalysis, BloatThresholds};
pub use coverage::{CoverageAnalysis, CoverageThresholds};
pub use relevance::{RelevanceAnalysis, RelevanceThresholds};
pub use store::{AnalysisRepository, KindUsage, ProjectRecalls, WorkflowKindUsage};

use systemprompt_models::brain::{BrainProposal, ProposalDraft};

#[must_use]
pub fn same_proposal(draft: &ProposalDraft, open: &BrainProposal) -> bool {
    draft.body == open.body
}

#[must_use]
pub fn fresh_drafts(drafts: Vec<ProposalDraft>, open: &[BrainProposal]) -> Vec<ProposalDraft> {
    let mut fresh: Vec<ProposalDraft> = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let stored = open.iter().any(|o| same_proposal(&draft, o));
        let repeated = fresh.iter().any(|f| f.body == draft.body);
        if !stored && !repeated {
            fresh.push(draft);
        }
    }
    fresh
}
