//! [`RelevanceAnalysis`].
//!
//! How often an injected fact of a kind was cited, per workflow the recall
//! selected. A kind cited rarely under a workflow gets a lower importance
//! weight there, one cited often a higher one, as one config diff over
//! `importance.yaml`. A raise is measured from the live weight (an absent
//! weight counts as 1.0) and stops at the 1.0 ceiling, so a weight already
//! at the ceiling is never proposed for a raise.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::brain::{AnalysisWindow, BrainAnalysis, BrainAnalysisError};
use systemprompt_identifiers::{FactKindId, WorkflowId};
use systemprompt_models::brain::{
    ImportanceConfig, ProposalBody, ProposalDraft, RELEVANCE_ANALYSIS, RelevanceDiff,
    WeightAdjustment,
};

use super::store::{AnalysisRepository, WorkflowKindUsage};
use crate::replay::overlay::ABSENT_WEIGHT;

pub const IMPORTANCE_DOC: &str = "importance.yaml";
const MAX_WEIGHT: f64 = 1.0;

/// When a citation rate moves a kind's weight, and by how much.
///
/// Rates outside `low..=high`, over at least `min_injections` injections,
/// move the weight by `step`.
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
pub fn live_weight(
    importance: &ImportanceConfig,
    workflow: Option<&WorkflowId>,
    kind: &FactKindId,
) -> f64 {
    let declared = workflow.map_or_else(
        || importance.base.kind_weight.get(kind),
        |workflow| {
            importance
                .in_context
                .workflow_weight
                .get(workflow)
                .and_then(|weights| weights.get(kind))
        },
    );
    declared.copied().unwrap_or(ABSENT_WEIGHT)
}

fn raised_factor(current: f64, step: f64) -> Option<f64> {
    if current >= MAX_WEIGHT || current <= 0.0 {
        return None;
    }
    let target = (current * (1.0 + step)).min(MAX_WEIGHT);
    std::iter::successors(Some(target / current), |factor| Some(factor.next_down()))
        .find(|factor| current * factor <= MAX_WEIGHT)
}

#[must_use]
pub fn weight_adjustment(
    usage: &WorkflowKindUsage,
    current: f64,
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
        raised_factor(current, thresholds.step)?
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
    importance: &ImportanceConfig,
    thresholds: RelevanceThresholds,
) -> Vec<ProposalDraft> {
    let adjustments: Vec<WeightAdjustment> = usage
        .iter()
        .filter_map(|u| {
            let current = live_weight(importance, u.workflow.as_ref(), &u.kind);
            weight_adjustment(u, current, thresholds)
        })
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
///
/// The live importance config it measures raises from is read at the
/// composition root and handed to the constructor.
#[derive(Debug, Clone)]
pub struct RelevanceAnalysis {
    store: AnalysisRepository,
    importance: ImportanceConfig,
    thresholds: RelevanceThresholds,
}

impl RelevanceAnalysis {
    #[must_use]
    pub const fn new(
        store: AnalysisRepository,
        importance: ImportanceConfig,
        thresholds: RelevanceThresholds,
    ) -> Self {
        Self {
            store,
            importance,
            thresholds,
        }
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
        Ok(relevance_drafts(&usage, &self.importance, self.thresholds))
    }
}
