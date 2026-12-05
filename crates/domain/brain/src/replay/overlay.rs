//! [`overlay()`]: applies a proposal's change to a copy of the declared brain,
//! so a replay can run the same window on the live declarations and on the
//! declarations the proposal would leave.
//!
//! A bloat retirement removes the kind's declaration; a relevance proposal
//! scales each named importance weight (an absent weight counts as 1.0) of
//! a kind that is still declared, and the result must still validate. A
//! materiality raise names no field to require, and a coverage or extension
//! proposal names no configuration change, so none of them has an overlay.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::brain::{
    BloatAction, BloatDiff, ImportanceConfig, OverlayEffect, ProposalBody, RelevanceDiff,
    WeightEffect, validate,
};

use crate::error::UnreplayableReason;
use crate::plane::DeclaredBrain;

pub const ABSENT_WEIGHT: f64 = 1.0;

pub fn overlay(
    body: &ProposalBody,
    declared: &mut DeclaredBrain,
) -> Result<OverlayEffect, UnreplayableReason> {
    match body {
        ProposalBody::Bloat(diff) => retire(diff, declared),
        ProposalBody::Relevance(diff) => reweight(diff, declared),
        ProposalBody::Coverage(_) | ProposalBody::Extension { .. } => {
            Err(UnreplayableReason::NoOverlay {
                analysis: body.analysis().to_owned(),
            })
        },
    }
}

fn retire(
    diff: &BloatDiff,
    declared: &mut DeclaredBrain,
) -> Result<OverlayEffect, UnreplayableReason> {
    if diff.action == BloatAction::RaiseMateriality {
        return Err(UnreplayableReason::NoConcreteChange);
    }
    let before = declared.kinds.len();
    declared.kinds.retain(|decl| decl.kind != diff.kind);
    if declared.kinds.len() == before {
        return Err(UnreplayableReason::KindNotDeclared(diff.kind.clone()));
    }
    Ok(OverlayEffect::RetireKind {
        kind: diff.kind.clone(),
    })
}

fn reweight(
    diff: &RelevanceDiff,
    declared: &mut DeclaredBrain,
) -> Result<OverlayEffect, UnreplayableReason> {
    if let Some(missing) = diff
        .adjustments
        .iter()
        .find(|a| !declared.kinds.iter().any(|decl| decl.kind == a.kind))
    {
        return Err(UnreplayableReason::KindNotDeclared(missing.kind.clone()));
    }
    let importance = declared
        .importance
        .get_or_insert_with(ImportanceConfig::default);
    let mut adjustments = Vec::with_capacity(diff.adjustments.len());
    for adjustment in &diff.adjustments {
        let weight = match &adjustment.workflow {
            None => importance
                .base
                .kind_weight
                .entry(adjustment.kind.clone())
                .or_insert(ABSENT_WEIGHT),
            Some(workflow) => importance
                .in_context
                .workflow_weight
                .entry(workflow.clone())
                .or_default()
                .entry(adjustment.kind.clone())
                .or_insert(ABSENT_WEIGHT),
        };
        let from = *weight;
        let to = from * adjustment.weight_factor;
        *weight = to;
        adjustments.push(WeightEffect {
            workflow: adjustment.workflow.clone(),
            kind: adjustment.kind.clone(),
            from,
            to,
            capture_visible: adjustment.workflow.is_none(),
        });
    }
    if adjustments
        .iter()
        .all(|a| (a.to - a.from).abs() < f64::EPSILON)
    {
        return Err(UnreplayableReason::NoConcreteChange);
    }
    validate(&declared.docs()).map_err(|e| UnreplayableReason::OverlayInvalid(Box::new(e)))?;
    Ok(OverlayEffect::Reweight { adjustments })
}
