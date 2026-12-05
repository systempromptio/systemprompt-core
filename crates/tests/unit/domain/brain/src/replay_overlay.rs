use std::collections::BTreeMap;

use systemprompt_brain::analyses::relevance::relevance_drafts;
use systemprompt_brain::analyses::{RelevanceThresholds, WorkflowKindUsage};
use systemprompt_brain::error::UnreplayableReason;
use systemprompt_brain::plane::DeclaredBrain;
use systemprompt_brain::replay::overlay;
use systemprompt_identifiers::{PipelineVersion, WorkflowId};
use systemprompt_models::brain::{
    BloatAction, BloatDiff, ChangeCounts, ChangeDelta, CoverageAction, CoverageNote,
    ImportanceConfig, KindDecl, Materiality, OverlayEffect, ProposalBody, ProposalKind,
    RelevanceDiff, ReplayReport, WeightAdjustment,
};

use crate::fixtures::kind;

fn decl(id: &str) -> KindDecl {
    KindDecl {
        kind: kind(id),
        subject: "project".to_owned(),
        description: None,
        fields: BTreeMap::new(),
        topics: Vec::new(),
        statement: "{subject}".to_owned(),
        identity: vec!["subject".to_owned()],
        materiality: Materiality::default(),
        review_after_days: None,
        extractor: None,
        asks: Vec::new(),
    }
}

fn declared(kinds: &[&str]) -> DeclaredBrain {
    DeclaredBrain {
        kinds: kinds.iter().map(|id| decl(id)).collect(),
        ..DeclaredBrain::default()
    }
}

fn bloat(id: &str, action: BloatAction) -> ProposalBody {
    ProposalBody::Bloat(BloatDiff {
        kind: kind(id),
        facts: 500,
        injections: 0,
        action,
    })
}

fn adjust(workflow: Option<&str>, id: &str, factor: f64) -> WeightAdjustment {
    WeightAdjustment {
        workflow: workflow.map(|w| WorkflowId::try_new(w).expect("workflow")),
        kind: kind(id),
        injected: 100,
        cited: 1,
        cite_rate: 0.01,
        weight_factor: factor,
    }
}

fn relevance(adjustments: Vec<WeightAdjustment>) -> ProposalBody {
    ProposalBody::Relevance(RelevanceDiff {
        target: "importance.yaml".to_owned(),
        adjustments,
    })
}

#[test]
fn a_retirement_removes_the_declared_kind_and_nothing_else() {
    let mut brain = declared(&["noisy", "kept"]);
    let effect = overlay(&bloat("noisy", BloatAction::RetireKind), &mut brain).expect("overlay");
    assert_eq!(
        effect,
        OverlayEffect::RetireKind {
            kind: kind("noisy")
        }
    );
    assert!(effect.capture_visible());
    assert_eq!(
        brain
            .kinds
            .iter()
            .map(|k| k.kind.as_str())
            .collect::<Vec<_>>(),
        vec!["kept"]
    );
}

#[test]
fn retiring_a_kind_no_longer_declared_is_unreplayable() {
    let mut brain = declared(&["kept"]);
    let refused = overlay(&bloat("gone", BloatAction::RetireKind), &mut brain);
    assert!(
        matches!(refused, Err(UnreplayableReason::KindNotDeclared(ref k)) if k.as_str() == "gone"),
        "{refused:?}"
    );
    assert_eq!(brain, declared(&["kept"]));
}

#[test]
fn a_materiality_raise_names_no_change_to_apply() {
    let mut brain = declared(&["noisy"]);
    let refused = overlay(&bloat("noisy", BloatAction::RaiseMateriality), &mut brain);
    assert!(
        matches!(refused, Err(UnreplayableReason::NoConcreteChange)),
        "{refused:?}"
    );
    assert_eq!(brain, declared(&["noisy"]));
}

#[test]
fn coverage_and_extension_proposals_have_no_overlay() {
    let coverage = ProposalBody::Coverage(CoverageNote {
        project: Some("billing".to_owned()),
        recalls: 40,
        empty: 30,
        action: CoverageAction::AddKindOrPathway,
    });
    let extension = ProposalBody::Extension {
        analysis: "duplicates".to_owned(),
        kind: ProposalKind::FactActions,
        note: serde_json::json!({}),
    };
    for body in [coverage, extension] {
        let mut brain = declared(&["kept"]);
        let refused = overlay(&body, &mut brain);
        assert!(
            matches!(refused, Err(UnreplayableReason::NoOverlay { ref analysis }) if analysis == body.analysis()),
            "{refused:?}"
        );
    }
}

#[test]
fn a_base_weight_is_scaled_from_one_and_is_capture_visible() {
    let mut brain = declared(&["low"]);
    let effect = overlay(&relevance(vec![adjust(None, "low", 0.5)]), &mut brain).expect("overlay");
    let importance = brain.importance.expect("importance declared");
    assert!((importance.base.kind_weight[&kind("low")] - 0.5).abs() < f64::EPSILON);
    assert!(effect.capture_visible());
}

#[test]
fn workflow_weights_alone_are_not_capture_visible() {
    let mut brain = declared(&["low"]);
    let effect = overlay(
        &relevance(vec![adjust(Some("billing"), "low", 0.5)]),
        &mut brain,
    )
    .expect("overlay");
    assert!(!effect.capture_visible());
    let OverlayEffect::Reweight { adjustments } = effect else {
        panic!("a relevance overlay reweights");
    };
    assert_eq!(adjustments.len(), 1);
    assert!((adjustments[0].to - 0.5).abs() < f64::EPSILON);
}

fn often_cited(id: &str) -> WorkflowKindUsage {
    WorkflowKindUsage {
        workflow: None,
        kind: kind(id),
        injections: 100,
        citations: 80,
    }
}

#[test]
fn a_raise_from_an_absent_weight_drafts_nothing() {
    let brain = declared(&["high"]);
    let importance = brain.importance.clone().unwrap_or_default();
    let drafts = relevance_drafts(
        &[often_cited("high")],
        &importance,
        RelevanceThresholds::default(),
    );
    assert!(drafts.is_empty(), "{drafts:?}");
}

#[test]
fn a_raise_from_below_the_ceiling_lands_at_one_and_replays() {
    let mut importance = ImportanceConfig::default();
    importance.base.kind_weight.insert(kind("high"), 0.95);
    let mut brain = DeclaredBrain {
        importance: Some(importance.clone()),
        ..declared(&["high"])
    };
    let drafts = relevance_drafts(
        &[often_cited("high")],
        &importance,
        RelevanceThresholds::default(),
    );
    assert_eq!(drafts.len(), 1, "{drafts:?}");

    let effect = overlay(&drafts[0].body, &mut brain).expect("the raise replays");

    let OverlayEffect::Reweight { adjustments } = effect else {
        panic!("a relevance overlay reweights");
    };
    assert!((adjustments[0].from - 0.95).abs() < f64::EPSILON);
    assert!(adjustments[0].to <= 1.0, "{adjustments:?}");
    assert!((adjustments[0].to - 1.0).abs() < 1e-9, "{adjustments:?}");
}

#[test]
fn a_weight_raised_after_drafting_is_refused_as_invalid() {
    let mut importance = ImportanceConfig::default();
    importance.base.kind_weight.insert(kind("high"), 0.9);
    let mut brain = DeclaredBrain {
        importance: Some(importance),
        ..declared(&["high"])
    };
    let refused = overlay(&relevance(vec![adjust(None, "high", 1.5)]), &mut brain);
    assert!(
        matches!(refused, Err(UnreplayableReason::OverlayInvalid(_))),
        "{refused:?}"
    );
}

#[test]
fn a_weight_on_an_undeclared_kind_names_the_kind() {
    let mut brain = declared(&["low"]);
    let refused = overlay(&relevance(vec![adjust(None, "ghost", 0.5)]), &mut brain);
    assert!(
        matches!(refused, Err(UnreplayableReason::KindNotDeclared(ref k)) if k.as_str() == "ghost"),
        "{refused:?}"
    );
    assert_eq!(brain, declared(&["low"]));
}

#[test]
fn a_unit_factor_is_no_concrete_change() {
    let mut brain = declared(&["low"]);
    let refused = overlay(&relevance(vec![adjust(None, "low", 1.0)]), &mut brain);
    assert!(
        matches!(refused, Err(UnreplayableReason::NoConcreteChange)),
        "{refused:?}"
    );
}

#[test]
fn the_delta_is_proposed_minus_baseline_per_field_and_kind() {
    let version = PipelineVersion::try_new("0123456789abcdef").expect("version");
    let mut baseline = ReplayReport::new(version.clone());
    baseline.events = 4;
    baseline.would_create = 3;
    baseline.per_kind.insert(
        kind("noisy"),
        ChangeCounts {
            create: 3,
            ..ChangeCounts::default()
        },
    );
    let mut proposed = ReplayReport::new(version);
    proposed.events = 4;
    proposed.unchanged = 1;
    proposed.per_kind.insert(
        kind("kept"),
        ChangeCounts {
            unchanged: 1,
            ..ChangeCounts::default()
        },
    );
    let delta = ChangeDelta::between(&baseline, &proposed);
    assert_eq!(delta.events, 0);
    assert_eq!(delta.would_create, -3);
    assert_eq!(delta.unchanged, 1);
    assert_eq!(delta.per_kind[&kind("noisy")].create, -3);
    assert_eq!(delta.per_kind[&kind("kept")].unchanged, 1);
}
