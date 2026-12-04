//! Tests for a document's proposals and live channel on `PhoneClient`: the
//! listing, one proposal, accepting and rejecting it, and the live events.

use systemprompt_client::PhoneClient;
use systemprompt_identifiers::{DocumentId, DocumentProposalId, SessionToken};
use systemprompt_models::documents::client::DocumentLiveEvent;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DOCUMENT: &str = "0b6f8a52-1c1e-4f43-9a4b-6a8d2b1f0c11";
const PROPOSAL: &str = "5d2c9e7a-3b4f-4c8e-8f1a-2e6b7c9d0a12";
const BASE: &str = "7a1e2b3c-4d5e-4f60-8172-839405162738";
const PROPOSED: &str = "9f8e7d6c-5b4a-4392-8170-6f5e4d3c2b1a";

fn phone(server: &MockServer) -> PhoneClient {
    PhoneClient::new(&server.uri(), SessionToken::new("session-token")).unwrap()
}

fn proposal(status: &str) -> serde_json::Value {
    serde_json::json!({
        "id": PROPOSAL,
        "document_id": DOCUMENT,
        "base_revision_id": BASE,
        "proposed_revision_id": PROPOSED,
        "proposer": "agent:writer",
        "actor_kind": "agent",
        "status": status,
        "created_at": "2026-12-01T09:00:00Z"
    })
}

fn proposals_path() -> String {
    format!("/api/v1/documents/{DOCUMENT}/proposals")
}

#[tokio::test]
async fn lists_a_documents_proposals() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(proposals_path()))
        .and(header("Authorization", "Bearer session-token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "proposals": [proposal("open")] })),
        )
        .mount(&server)
        .await;

    let listing = phone(&server)
        .list_document_proposals(&DocumentId::new(DOCUMENT))
        .await
        .unwrap();

    assert_eq!(listing.proposals.len(), 1);
    assert_eq!(listing.proposals[0].id, DocumentProposalId::new(PROPOSAL));
    assert_eq!(listing.proposals[0].status, "open");
}

#[tokio::test]
async fn reads_one_proposal_with_its_changes() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{}/{PROPOSAL}", proposals_path())))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "proposal": proposal("open"),
            "changes": [{ "node": "n1", "kind": "changed", "before": "old", "after": "new" }]
        })))
        .mount(&server)
        .await;

    let detail = phone(&server)
        .read_document_proposal(
            &DocumentId::new(DOCUMENT),
            &DocumentProposalId::new(PROPOSAL),
        )
        .await
        .unwrap();

    assert_eq!(detail.changes.len(), 1);
    assert_eq!(detail.changes[0].after.as_deref(), Some("new"));
}

#[tokio::test]
async fn accepting_posts_no_note() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("{}/{PROPOSAL}/accept", proposals_path())))
        .and(body_json(serde_json::json!({})))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "proposal": proposal("accepted") })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let reviewed = phone(&server)
        .review_document_proposal(
            &DocumentId::new(DOCUMENT),
            &DocumentProposalId::new(PROPOSAL),
            true,
            Some("ignored on accept"),
        )
        .await
        .unwrap();

    assert_eq!(reviewed.proposal.status, "accepted");
}

#[tokio::test]
async fn rejecting_posts_its_note() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("{}/{PROPOSAL}/reject", proposals_path())))
        .and(body_json(serde_json::json!({ "note": "not this way" })))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "proposal": proposal("rejected") })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let reviewed = phone(&server)
        .review_document_proposal(
            &DocumentId::new(DOCUMENT),
            &DocumentProposalId::new(PROPOSAL),
            false,
            Some("not this way"),
        )
        .await
        .unwrap();

    assert_eq!(reviewed.proposal.status, "rejected");
}

#[tokio::test]
async fn a_refused_review_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("{}/{PROPOSAL}/accept", proposals_path())))
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;

    let refused = phone(&server)
        .review_document_proposal(
            &DocumentId::new(DOCUMENT),
            &DocumentProposalId::new(PROPOSAL),
            true,
            None,
        )
        .await;

    assert!(refused.is_err());
}

#[tokio::test]
async fn the_live_channel_hands_on_proposal_events_and_ends_when_closed() {
    let server = MockServer::start().await;
    let opened = serde_json::json!({
        "document_id": DOCUMENT,
        "proposal_id": PROPOSAL,
        "status": "open",
        "proposer_id": "3c4d5e6f-7a8b-4c9d-8e0f-1a2b3c4d5e6f",
        "base_revision_id": BASE,
        "proposed_revision_id": PROPOSED
    });
    let body = format!(
        "id: 1\nevent: presence.joined\ndata: {{}}\n\nid: 2\nevent: document.proposal.opened\ndata: {opened}\n\nid: 3\nevent: document.live.closed\ndata: {{\"document_id\":\"{DOCUMENT}\"}}\n\n"
    );
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/documents/{DOCUMENT}/live")))
        .and(header("Accept", "text/event-stream"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let mut live = phone(&server)
        .follow_document(&DocumentId::new(DOCUMENT))
        .await
        .unwrap();

    let event = live.next().await.unwrap();
    assert!(event.touches_proposals());
    assert_eq!(event.document_id(), Some(&DocumentId::new(DOCUMENT)));
    assert!(matches!(event, DocumentLiveEvent::ProposalOpened { .. }));
    assert_eq!(live.next().await, None);
}

#[tokio::test]
async fn a_refused_live_channel_does_not_open() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/documents/{DOCUMENT}/live")))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let refused = phone(&server)
        .follow_document(&DocumentId::new(DOCUMENT))
        .await;

    assert!(refused.is_err());
}
