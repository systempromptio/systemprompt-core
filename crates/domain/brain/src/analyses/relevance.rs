//! [`RelevanceAnalysis`].
//!
//! How often an injected fact of a kind was cited, per workflow the recall
//! selected. A kind cited rarely under a workflow gets a lower importance
//! weight there, one cited often a higher one, as one config diff over
//! `importance.yaml`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::brain::{AnalysisWindow, BrainAnalysis, BrainAnalysisError};
use systemprompt_models::brain::{
    ProposalBody, ProposalDraft, RELEVANCE_ANALYSIS, RelevanceDiff, WeightAdjustment,
};

use super::store::{AnalysisRepository, WorkflowKindUsage};

pub const IMPORTANCE_DOC: &str = "importance.yaml";

/// Citation rates outside `low..=high`, over at least `min_injections`
/// injections, move a kind's weight by `step`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RelevanceThresholds {
    pub min_injections: i64,
    pub low: f64,
    pub high: f64,
    pub step: f64,
}

impl Default for RelevanceThresholds {
    fn default() -> Self {
        Self {
            min_injections: 20,
            low: 0.05,
            high: 0.5,
            step: 0.5,
        }
    }
}

#[must_use]
pub fn weight_adjustment(
    usage: &WorkflowKindUsage,
    thresholds: RelevanceThresholds,
) -> Option<WeightAdjustment> {
    if usage.injections < thresholds.min_injections.max(1) {
        return None;
    }
    #[expect(clippy::cast_precision_loss, reason = "counts far below 2^52")]
    let cite_rate = usage.citations as f64 / usage.injections as f64;
    let weight_factor = if cite_rate < thresholds.low {
        1.0 - thresholds.step
    } else if cite_rate > thresholds.high {
        1.0 + thresholds.step
    } else {
        return None;
    };
    Some(WeightAdjustment {
        workflow: usage.workflow.clone(),
        kind: usage.kind.clone(),
        injected: usage.injections,
        cited: usage.citations,
        cite_rate,
        weight_factor,
    })
}

#[must_use]
pub fn relevance_drafts(
    usage: &[WorkflowKindUsage],
    thresholds: RelevanceThresholds,
) -> Vec<ProposalDraft> {
    let adjustments: Vec<WeightAdjustment> = usage
        .iter()
        .filter_map(|u| weight_adjustment(u, thresholds))
        .collect();
    if adjustments.is_empty() {
        return Vec::new();
    }
    let summary = format!(
        "Adjust {} importance weights by citation rate per workflow and kind",
        adjustments.len()
    );
    vec![ProposalDraft {
        summary,
        body: ProposalBody::Relevance(RelevanceDiff {
            target: IMPORTANCE_DOC.to_owned(),
            adjustments,
        }),
    }]
}

/// Drafts weight adjustments from injected versus cited counts.
#[derive(Debug, Clone)]
pub struct RelevanceAnalysis {
    store: AnalysisRepository,
    thresholds: RelevanceThresholds,
}

impl RelevanceAnalysis {
    #[must_use]
    pub const fn new(store: AnalysisRepository, thresholds: RelevanceThresholds) -> Self {
        Self { store, thresholds }
    }
}

#[async_trait::async_trait]
impl BrainAnalysis for RelevanceAnalysis {
    fn name(&self) -> &'static str {
        RELEVANCE_ANALYSIS
    }

    async fn analyse(
        &self,
        window: AnalysisWindow,
    ) -> Result<Vec<ProposalDraft>, BrainAnalysisError> {
        let usage = self.store.workflow_kind_usage(window).await?;
        Ok(relevance_drafts(&usage, self.thresholds))
    }
}
