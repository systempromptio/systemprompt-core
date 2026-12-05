use chrono::Utc;
use systemprompt_brain::analyses::bloat::{bloat_decision, bloat_drafts};
use systemprompt_brain::analyses::coverage::{coverage_drafts, under_covered};
use systemprompt_brain::analyses::relevance::{relevance_drafts, weight_adjustment};
use systemprompt_brain::analyses::{
    BloatThresholds, CoverageThresholds, KindUsage, ProjectRecalls, RelevanceThresholds,
    WorkflowKindUsage, fresh_drafts,
};
use systemprompt_identifiers::{BrainProposalId, WorkflowId};
use systemprompt_models::brain::{
    BLOAT_ANALYSIS, BloatAction, BloatDiff, BrainProposal, ImportanceConfig, ProposalBody,
    ProposalDraft, ProposalKind, ProposalStatus,
};

fn weighted(weights: &[(&str, f64)]) -> ImportanceConfig {
    let mut importance = ImportanceConfig::default();
    for (kind, weight) in weights {
        importance
            .base
            .kind_weight
            .insert(crate::fixtures::kind(kind), *weight);
    }
    importance
}

fn usage(kind: &str, facts: i64, injections: i64, citations: i64) -> KindUsage {
    KindUsage {
        kind: crate::fixtures::kind(kind),
        facts,
        injections,
        citations,
    }
}

fn cited(workflow: Option<&str>, kind: &str, injections: i64, citations: i64) -> WorkflowKindUsage {
    WorkflowKindUsage {
        workflow: workflow.map(|w| WorkflowId::try_new(w).expect("workflow")),
        kind: crate::fixtures::kind(kind),
        injections,
        citations,
    }
}

fn retire(kind: &str, facts: i64) -> ProposalDraft {
    ProposalDraft {
        summary: "s".to_owned(),
        body: ProposalBody::Bloat(BloatDiff {
            kind: crate::fixtures::kind(kind),
            facts,
            injections: 0,
            action: BloatAction::RetireKind,
        }),
    }
}

fn extension(analysis: &str, note: serde_json::Value) -> ProposalDraft {
    ProposalDraft {
        summary: "s".to_owned(),
        body: ProposalBody::Extension {
            analysis: analysis.to_owned(),
            kind: ProposalKind::ConfigDiff,
            note,
        },
    }
}

fn open(draft: &ProposalDraft) -> BrainProposal {
    BrainProposal {
        id: BrainProposalId::generate(),
        body: draft.body.clone(),
        status: ProposalStatus::Open,
        summary: "other summary".to_owned(),
        created_at: Utc::now(),
        decided_by: None,
        decided_at: None,
    }
}

#[test]
fn few_facts_are_never_bloat() {
    let t = BloatThresholds::default();
    assert_eq!(bloat_decision(&usage("a", t.min_facts - 1, 0, 0), t), None);
}

#[test]
fn many_facts_never_injected_retire_the_kind() {
    let t = BloatThresholds::default();
    assert_eq!(
        bloat_decision(&usage("a", 500, 0, 0), t),
        Some(BloatAction::RetireKind)
    );
}

#[test]
fn rare_injection_raises_materiality_and_common_injection_does_not() {
    let t = BloatThresholds::default();
    assert_eq!(
        bloat_decision(&usage("a", 1000, 10, 0), t),
        Some(BloatAction::RaiseMateriality)
    );
    assert_eq!(bloat_decision(&usage("a", 1000, 11, 0), t), None);
}

#[test]
fn bloat_draft_is_a_config_diff_naming_the_kind() {
    let drafts = bloat_drafts(
        &[usage("noisy", 500, 0, 0), usage("ok", 500, 400, 0)],
        BloatThresholds::default(),
    );
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].body.analysis(), BLOAT_ANALYSIS);
    assert_eq!(drafts[0].body.kind(), ProposalKind::ConfigDiff);
    let ProposalBody::Bloat(diff) = &drafts[0].body else {
        panic!("a bloat draft carries a bloat diff: {:?}", drafts[0].body);
    };
    assert_eq!(diff.kind.as_str(), "noisy");
    assert_eq!(diff.action, BloatAction::RetireKind);
}

#[test]
fn relevance_lowers_uncited_and_raises_cited_kinds() {
    let t = RelevanceThresholds::default();
    let low = weight_adjustment(&cited(None, "low", 100, 1), 1.0, t).expect("low");
    assert!(low.weight_factor < 1.0);
    let high = weight_adjustment(&cited(None, "high", 100, 80), 0.5, t).expect("high");
    assert!(high.weight_factor > 1.0);
    assert!(weight_adjustment(&cited(None, "mid", 100, 20), 0.5, t).is_none());
    assert!(weight_adjustment(&cited(None, "thin", t.min_injections - 1, 0), 0.5, t).is_none());
}

#[test]
fn relevance_drafts_one_diff_or_none() {
    let t = RelevanceThresholds::default();
    let importance = weighted(&[("high", 0.5)]);
    assert!(relevance_drafts(&[cited(None, "mid", 100, 20)], &importance, t).is_empty());
    let drafts = relevance_drafts(
        &[cited(None, "low", 100, 1), cited(None, "high", 100, 80)],
        &importance,
        t,
    );
    assert_eq!(drafts.len(), 1);
    let ProposalBody::Relevance(diff) = &drafts[0].body else {
        panic!(
            "a relevance draft carries a relevance diff: {:?}",
            drafts[0].body
        );
    };
    assert_eq!(diff.adjustments.len(), 2);
}

#[test]
fn relevance_adjusts_a_kind_per_workflow() {
    let t = RelevanceThresholds::default();
    let usage = [
        cited(Some("billing"), "decision", 100, 1),
        cited(Some("support"), "decision", 100, 80),
        cited(None, "decision", 100, 20),
    ];
    let adjusted: Vec<_> = usage
        .iter()
        .filter_map(|u| weight_adjustment(u, 0.5, t))
        .map(|a| {
            (
                a.workflow.map(|w| w.as_str().to_owned()),
                a.weight_factor > 1.0,
            )
        })
        .collect();
    assert_eq!(
        adjusted,
        vec![
            (Some("billing".to_owned()), false),
            (Some("support".to_owned()), true),
        ]
    );
}

#[test]
fn coverage_flags_projects_whose_recalls_come_back_empty() {
    let t = CoverageThresholds::default();
    let empty = ProjectRecalls {
        project: Some("billing".to_owned()),
        recalls: 40,
        empty: 30,
    };
    let fine = ProjectRecalls {
        project: None,
        recalls: 40,
        empty: 5,
    };
    assert!(under_covered(&empty, t));
    assert!(!under_covered(&fine, t));
    let drafts = coverage_drafts(&[empty, fine], t);
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].body.kind(), ProposalKind::FactActions);
}

#[test]
fn a_draft_matching_an_open_proposal_is_not_stored_again() {
    let first = retire("a", 1);
    let again = retire("a", 1);
    let other = retire("b", 1);
    let fresh = fresh_drafts(vec![again, other.clone()], &[open(&first)]);
    assert_eq!(fresh, vec![other]);
}

#[test]
fn the_same_body_from_another_analysis_is_kept_and_repeats_collapse() {
    let note = serde_json::json!({"kind": "a"});
    let a = extension("custom", note.clone());
    let b = extension("other", note);
    let fresh = fresh_drafts(vec![a.clone(), a.clone(), b.clone()], &[]);
    assert_eq!(fresh, vec![a, b]);
}
