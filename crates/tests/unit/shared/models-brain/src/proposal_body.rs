use serde_json::json;
use systemprompt_identifiers::FactKindId;
use systemprompt_models::brain::{
    BloatAction, BloatDiff, BrainProposal, ProposalBody, ProposalBodyError, ProposalKind,
    StoredBody,
};

fn stored(analysis: &str, kind: ProposalKind, body: serde_json::Value) -> StoredBody {
    StoredBody {
        analysis: analysis.to_owned(),
        kind,
        body,
    }
}

#[test]
fn a_core_body_round_trips_through_its_columns() {
    let body = ProposalBody::Bloat(BloatDiff {
        kind: FactKindId::try_new("noisy").expect("kind"),
        facts: 500,
        injections: 0,
        action: BloatAction::RetireKind,
    });
    let columns = stored(
        body.analysis(),
        body.kind(),
        body.content().expect("content"),
    );
    assert_eq!(columns.analysis, "bloat");
    assert_eq!(columns.kind, ProposalKind::ConfigDiff);
    assert_eq!(ProposalBody::try_from(columns).expect("decode"), body);
}

#[test]
fn an_unknown_analysis_decodes_as_an_extension_body_with_its_kind() {
    let decoded = ProposalBody::try_from(stored(
        "duplicates",
        ProposalKind::FactActions,
        json!({"actions": []}),
    ))
    .expect("decode");
    assert_eq!(
        decoded,
        ProposalBody::Extension {
            analysis: "duplicates".to_owned(),
            kind: ProposalKind::FactActions,
            note: json!({"actions": []}),
        }
    );
}

#[test]
fn a_core_analysis_with_a_foreign_body_is_refused() {
    let refused = ProposalBody::try_from(stored(
        "bloat",
        ProposalKind::ConfigDiff,
        json!({"drop": ["pricing"]}),
    ));
    assert!(
        matches!(refused, Err(ProposalBodyError::Body { ref analysis, .. }) if analysis == "bloat"),
        "{refused:?}"
    );
}

#[test]
fn a_core_analysis_under_the_wrong_kind_is_refused() {
    let refused = ProposalBody::try_from(stored(
        "coverage",
        ProposalKind::ConfigDiff,
        json!({"project": null, "recalls": 40, "empty": 30, "action": "add_kind_or_pathway"}),
    ));
    assert!(
        matches!(refused, Err(ProposalBodyError::KindMismatch { .. })),
        "{refused:?}"
    );
}

#[test]
fn a_proposal_keeps_its_analysis_kind_and_body_keys_on_the_wire() {
    let wire = json!({
        "id": "00000000-0000-4000-8000-0000000000b1",
        "analysis": "relevance",
        "kind": "config_diff",
        "status": "open",
        "summary": "Adjust 1 importance weights",
        "body": {
            "target": "importance.yaml",
            "adjustments": [{
                "workflow": null, "kind": "decision", "injected": 100, "cited": 1,
                "cite_rate": 0.01, "weight_factor": 0.5
            }]
        },
        "created_at": "2026-01-01T00:00:00Z",
        "decided_by": null,
        "decided_at": null
    });
    let proposal: BrainProposal = serde_json::from_value(wire.clone()).expect("decode");
    assert!(matches!(proposal.body, ProposalBody::Relevance(_)));
    assert_eq!(serde_json::to_value(&proposal).expect("encode"), wire);
}
