//! [`BloatAnalysis`].
//!
//! A kind that holds many live facts recall almost never injects costs
//! extraction and storage for nothing. It drafts a config diff that retires
//! the kind when nothing was injected, else raises its materiality bar.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::brain::{AnalysisWindow, BrainAnalysis, BrainAnalysisError};
use systemprompt_models::brain::{
    BLOAT_ANALYSIS, BloatAction, BloatDiff, ProposalBody, ProposalDraft,
};

use super::store::{AnalysisRepository, KindUsage};

/// When a kind counts as bloated: at least `min_facts` live facts and at
/// most one injection per `facts_per_injection` facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BloatThresholds {
    pub min_facts: i64,
    pub facts_per_injection: i64,
}

impl Default for BloatThresholds {
    fn default() -> Self {
        Self {
            min_facts: 50,
            facts_per_injection: 100,
        }
    }
}

#[must_use]
pub fn bloat_decision(usage: &KindUsage, thresholds: BloatThresholds) -> Option<BloatAction> {
    if usage.facts < thresholds.min_facts {
        return None;
    }
    if usage.injections == 0 {
        return Some(BloatAction::RetireKind);
    }
    let per_injection = thresholds.facts_per_injection.max(1);
    (usage.injections.saturating_mul(per_injection) <= usage.facts)
        .then_some(BloatAction::RaiseMateriality)
}

#[must_use]
pub fn bloat_drafts(usage: &[KindUsage], thresholds: BloatThresholds) -> Vec<ProposalDraft> {
    usage
        .iter()
        .filter_map(|u| bloat_decision(u, thresholds).map(|action| (u, action)))
        .map(|(u, action)| ProposalDraft {
            summary: format!(
                "Kind {} holds {} live facts but was injected {} times",
                u.kind, u.facts, u.injections
            ),
            body: ProposalBody::Bloat(BloatDiff {
                kind: u.kind.clone(),
                facts: u.facts,
                injections: u.injections,
                action,
            }),
        })
        .collect()
}

/// Drafts bloat proposals from the kind usage aggregate.
#[derive(Debug, Clone)]
pub struct BloatAnalysis {
    store: AnalysisRepository,
    thresholds: BloatThresholds,
}

impl BloatAnalysis {
    #[must_use]
    pub const fn new(store: AnalysisRepository, thresholds: BloatThresholds) -> Self {
        Self { store, thresholds }
    }
}

#[async_trait::async_trait]
impl BrainAnalysis for BloatAnalysis {
    fn name(&self) -> &'static str {
        BLOAT_ANALYSIS
    }

    async fn analyse(
        &self,
        window: AnalysisWindow,
    ) -> Result<Vec<ProposalDraft>, BrainAnalysisError> {
        let usage = self.store.kind_usage(window).await?;
        Ok(bloat_drafts(&usage, self.thresholds))
    }
}
