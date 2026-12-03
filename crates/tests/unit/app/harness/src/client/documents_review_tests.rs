//! [`ProposalReview`]: a proposal detail read as diff lines, block by block,
//! and the added and removed counts.

use systemprompt_harness::client::documents::ProposalReview;
use systemprompt_models::documents::client::{DriveProposalDetail, ProposalChangeKind};

fn detail(changes: serde_json::Value) -> DriveProposalDetail {
    serde_json::from_value(serde_json::json!({
        "proposal": {
            "id": "5d2c9e7a-3b4f-4c8e-8f1a-2e6b7c9d0a12",
            "document_id": "0b6f8a52-1c1e-4f43-9a4b-6a8d2b1f0c11",
            "base_revision_id": "7a1e2b3c-4d5e-4f60-8172-839405162738",
            "proposed_revision_id": "9f8e7d6c-5b4a-4392-8170-6f5e4d3c2b1a",
            "proposer": "agent:writer",
            "actor_kind": "agent",
            "status": "open",
            "created_at": "2026-12-01T09:00:00Z"
        },
        "changes": changes
    }))
    .unwrap()
}

fn lines(review: &ProposalReview, change: usize) -> Vec<(String, String)> {
    review.changes[change]
        .lines
        .iter()
        .map(|line| (format!("{:?}", line.kind), line.text.clone()))
        .collect()
}

fn line(kind: &str, text: &str) -> (String, String) {
    (kind.to_owned(), text.to_owned())
}

#[test]
fn an_inserted_block_is_added_lines() {
    let review = ProposalReview::of(detail(serde_json::json!([
        { "node": "n1", "kind": "added", "after": "first\nsecond" }
    ])));

    assert_eq!(review.changes[0].kind, ProposalChangeKind::Added);
    assert_eq!(
        lines(&review, 0),
        vec![line("Added", "first"), line("Added", "second")]
    );
    assert_eq!((review.stat.added, review.stat.removed), (2, 0));
}

#[test]
fn a_deleted_block_is_removed_lines() {
    let review = ProposalReview::of(detail(serde_json::json!([
        { "node": "n2", "kind": "removed", "before": "gone" }
    ])));

    assert_eq!(review.changes[0].kind, ProposalChangeKind::Removed);
    assert_eq!(lines(&review, 0), vec![line("Removed", "gone")]);
    assert_eq!((review.stat.added, review.stat.removed), (0, 1));
}

#[test]
fn a_replaced_block_is_its_old_text_removed_then_its_new_text_added() {
    let review = ProposalReview::of(detail(serde_json::json!([
        { "node": "n3", "kind": "changed", "before": "old", "after": "new\nmore" }
    ])));

    assert_eq!(
        lines(&review, 0),
        vec![
            line("Removed", "old"),
            line("Added", "new"),
            line("Added", "more")
        ]
    );
    assert!(
        review.changes[0]
            .lines
            .iter()
            .all(|line| line.old_line.is_none() && line.new_line.is_none())
    );
    assert_eq!((review.stat.added, review.stat.removed), (2, 1));
}

#[test]
fn the_counts_sum_every_block() {
    let review = ProposalReview::of(detail(serde_json::json!([
        { "node": "n1", "kind": "added", "after": "a" },
        { "node": "n2", "kind": "removed", "before": "b" },
        { "node": "n3", "kind": "changed", "before": "c", "after": "d" }
    ])));

    assert_eq!(review.changes.len(), 3);
    assert_eq!((review.stat.added, review.stat.removed), (2, 2));
    assert_eq!(review.proposal.status, "open");
}
