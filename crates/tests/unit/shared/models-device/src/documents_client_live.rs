use serde_json::json;
use systemprompt_models::documents::DocumentEventName;
use systemprompt_models::documents::client::{
    DocumentLiveEvent, DriveProposalDetail, DriveReviewed, ProposalChangeKind, ReviewNote,
};

const DOC: &str = "6f1c2b8e-1d2a-4c3b-9e8f-0a1b2c3d4e5f";
const REV: &str = "11111111-2222-4333-8444-555555555555";
const LANDED: &str = "33333333-4444-4555-8666-777777777777";
const PROPOSAL: &str = "22222222-3333-4444-8555-666666666666";
const SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const USER: &str = "1ecce4e3-bc87-441d-b374-ea29bab88da8";

fn proposal_event(status: &str, landed: Option<&str>) -> String {
    json!({
        "document_id": DOC, "proposal_id": PROPOSAL, "status": status, "proposer_id": USER,
        "base_revision_id": REV, "proposed_revision_id": REV, "landed_revision_id": landed
    })
    .to_string()
}

fn proposal_json() -> serde_json::Value {
    json!({
        "id": PROPOSAL, "document_id": DOC, "base_revision_id": REV, "proposed_revision_id": REV,
        "proposer": USER, "actor_kind": "agent", "status": "open", "created_at": "t"
    })
}

#[test]
fn a_revision_frame_decodes() {
    let data = json!({
        "document_id": DOC, "revision_id": REV, "content_sha256": SHA256, "author_id": USER,
        "actor_kind": "agent", "origin_kind": "api"
    })
    .to_string();
    let event = DocumentLiveEvent::decode("document.revision.created", &data);
    let DocumentLiveEvent::RevisionCreated {
        document_id,
        revision_id,
    } = &event
    else {
        panic!("expected a revision, got {event:?}");
    };
    assert_eq!(document_id.to_string(), DOC);
    assert_eq!(revision_id.to_string(), REV);
    assert!(!event.touches_proposals());
}

#[test]
fn each_proposal_transition_decodes_to_its_own_variant() {
    let opened = DocumentLiveEvent::decode(
        DocumentEventName::ProposalOpened.as_str(),
        &proposal_event("open", None),
    );
    assert!(matches!(opened, DocumentLiveEvent::ProposalOpened { .. }));
    let accepted = DocumentLiveEvent::decode(
        DocumentEventName::ProposalAccepted.as_str(),
        &proposal_event("accepted", Some(LANDED)),
    );
    let DocumentLiveEvent::ProposalAccepted {
        landed_revision_id, ..
    } = &accepted
    else {
        panic!("expected an accept, got {accepted:?}");
    };
    assert_eq!(
        landed_revision_id.as_ref().map(ToString::to_string),
        Some(LANDED.to_owned())
    );
    let rejected = DocumentLiveEvent::decode(
        DocumentEventName::ProposalRejected.as_str(),
        &proposal_event("rejected", None),
    );
    assert!(matches!(
        rejected,
        DocumentLiveEvent::ProposalRejected { .. }
    ));
    let superseded = DocumentLiveEvent::decode(
        DocumentEventName::ProposalSuperseded.as_str(),
        &proposal_event("superseded", None),
    );
    assert!(matches!(
        superseded,
        DocumentLiveEvent::ProposalSuperseded { .. }
    ));
    for event in [&opened, &accepted, &rejected, &superseded] {
        assert!(event.touches_proposals());
        assert_eq!(
            event.document_id().map(ToString::to_string),
            Some(DOC.to_owned())
        );
    }
}

const COMMENT: &str = "44444444-5555-4666-8777-888888888888";
const REQUEST: &str = "55555555-6666-4777-8888-999999999999";
const GRANTEE: &str = "2ecce4e3-bc87-441d-b374-ea29bab88da9";

#[test]
fn comment_share_and_access_request_frames_decode_with_their_actor() {
    let created = DocumentLiveEvent::decode(
        "document.comment.created",
        &json!({"document_id": DOC, "comment_id": COMMENT, "node_id": "n1", "author_id": USER})
            .to_string(),
    );
    let DocumentLiveEvent::CommentCreated {
        comment_id,
        parent_id,
        ..
    } = &created
    else {
        panic!("expected a created comment, got {created:?}");
    };
    assert_eq!(comment_id.to_string(), COMMENT);
    assert!(parent_id.is_none());
    let resolved = DocumentLiveEvent::decode(
        "document.comment.resolved",
        &json!({"document_id": DOC, "comment_id": COMMENT, "resolved_by": USER}).to_string(),
    );
    assert!(matches!(
        resolved,
        DocumentLiveEvent::CommentResolved { .. }
    ));
    let shared = DocumentLiveEvent::decode(
        "document.shared",
        &json!({
            "document_id": DOC, "document_name": "Plan", "recipient_user_id": GRANTEE,
            "subject_kind": "user", "subject_value": GRANTEE, "level": "edit", "by": USER,
            "shared_by": "Ada", "v": 1
        })
        .to_string(),
    );
    let DocumentLiveEvent::Shared { grantee, .. } = &shared else {
        panic!("expected a share, got {shared:?}");
    };
    assert_eq!(grantee.to_string(), GRANTEE);
    let requested = DocumentLiveEvent::decode(
        "document.access_requested",
        &json!({
            "document_id": DOC, "document_name": "Plan", "request_id": REQUEST,
            "requester_user_id": USER, "requester_display": "Ada", "level": "view"
        })
        .to_string(),
    );
    let DocumentLiveEvent::AccessRequested { request_id, .. } = &requested else {
        panic!("expected an access request, got {requested:?}");
    };
    assert_eq!(request_id.to_string(), REQUEST);
    for event in [&created, &resolved, &shared, &requested] {
        assert_eq!(
            event.actor().map(ToString::to_string),
            Some(USER.to_owned())
        );
        assert_eq!(
            event.document_id().map(ToString::to_string),
            Some(DOC.to_owned())
        );
        assert!(!event.touches_proposals());
    }
}

#[test]
fn other_events_and_undecodable_payloads_are_other() {
    for name in DocumentEventName::ALL {
        let decoded = DocumentLiveEvent::decode(name.as_str(), "{}");
        assert_eq!(decoded, DocumentLiveEvent::Other, "{}", name.as_str());
    }
    assert_eq!(
        DocumentLiveEvent::decode("document.live.ready", "{}"),
        DocumentLiveEvent::Other
    );
    assert_eq!(
        DocumentLiveEvent::decode("document.proposal.opened", "not json"),
        DocumentLiveEvent::Other
    );
    assert!(DocumentLiveEvent::Other.document_id().is_none());
}

#[test]
fn a_proposal_detail_and_a_review_answer_decode() {
    let detail: DriveProposalDetail = serde_json::from_value(json!({
        "proposal": proposal_json(),
        "lines": ["n1:abcd1234| Hello"],
        "changes": [
            { "node": "n1", "kind": "changed", "before": "Hola", "after": "Hello" },
            { "node": "n2", "kind": "removed", "before": "Bye", "after": null }
        ]
    }))
    .unwrap();
    assert_eq!(detail.changes.len(), 2);
    assert_eq!(detail.changes[0].kind, ProposalChangeKind::Changed);
    assert!(detail.changes[1].after.is_none());
    let reviewed: DriveReviewed =
        serde_json::from_value(json!({ "proposal": proposal_json() })).unwrap();
    assert!(reviewed.revision.is_none());
    assert!(!reviewed.rebased);
    assert_eq!(
        serde_json::to_value(ReviewNote::default()).unwrap(),
        json!({})
    );
    assert_eq!(
        serde_json::to_value(ReviewNote {
            note: Some("too long".to_owned())
        })
        .unwrap(),
        json!({ "note": "too long" })
    );
}
