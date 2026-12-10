use serde_json::json;
use systemprompt_device::client::ClientError;
use systemprompt_drive::DriveError;
use systemprompt_identifiers::{ContextId, DocumentId, DocumentProposalId};
use systemprompt_models::documents::client::{CreateDocumentRequest, DocumentLiveEvent};

use crate::support::{FakeInstance, FakeResponse, eventually, sha256};

const CONTEXT: &str = "5d1e7c2a-8b3f-4a6d-9e0c-1f2a3b4c5d6e";

fn context() -> ContextId {
    ContextId::try_new(CONTEXT).unwrap()
}

#[tokio::test]
async fn a_context_is_renamed_on_its_own_route() {
    let fake = FakeInstance::start(|_| FakeResponse::json(200, &json!({}))).await;
    fake.drive()
        .rename_context(&context(), "Notes")
        .await
        .unwrap();
    let sent = fake.last();
    assert_eq!(sent.method, "PUT");
    assert_eq!(sent.path(), format!("/api/v1/core/contexts/{CONTEXT}"));
    assert_eq!(sent.json(), json!({ "name": "Notes" }));
    assert_eq!(
        sent.header("authorization"),
        Some("Bearer header.claims.signature")
    );
    assert_eq!(fake.requests().len(), 1);
}

#[tokio::test]
async fn a_created_context_answers_its_typed_id() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::json(
            201,
            &json!({ "data": { "context_id": CONTEXT, "name": "Notes" } }),
        )
    })
    .await;
    assert_eq!(
        fake.drive().create_context("Notes").await.unwrap(),
        context()
    );
    let malformed = FakeInstance::start(|_| {
        FakeResponse::json(
            201,
            &json!({ "data": { "context_id": "ctx-1", "name": "Notes" } }),
        )
    })
    .await;
    assert!(malformed.drive().create_context("Notes").await.is_err());
}

#[tokio::test]
async fn a_write_names_its_context_in_a_header() {
    let fake = FakeInstance::start(|_| FakeResponse::json(201, &json!({}))).await;
    let request = CreateDocumentRequest {
        template_id: "blank".to_owned(),
        name: "Notes".to_owned(),
        folder_id: None,
    };
    let undecodable = fake
        .drive()
        .create_document(&request, Some(&context()))
        .await;
    assert!(undecodable.is_err());
    assert_eq!(fake.last().header("x-context-id"), Some(CONTEXT));
    assert!(fake.drive().create_document(&request, None).await.is_err());
    assert_eq!(fake.last().header("x-context-id"), None);
}

#[tokio::test]
async fn a_refused_token_is_minted_again_once() {
    let fake = FakeInstance::start(|_| FakeResponse::json(401, &json!({}))).await;
    let refused = fake
        .drive()
        .rename_context(&context(), "Notes")
        .await
        .unwrap_err();
    assert!(matches!(
        refused,
        DriveError::Client(ClientError::RouteRefused { .. })
    ));
    assert_eq!(fake.requests().len(), 2);
}

#[tokio::test]
async fn an_upload_opens_with_the_digest_and_size_of_its_bytes() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::json(
            201,
            &json!({
                "upload_id": "0b1c2d3e-4f50-4617-8293-a4b5c6d7e8f9",
                "name": "a.txt", "mime": "text/plain", "size": 3,
                "sha256": sha256(b"abc"), "part_size": 8, "part_count": 1, "status": "open",
                "missing_parts": [1], "expires_at": "2026-11-26T00:00:00Z"
            }),
        )
    })
    .await;
    let opened = fake
        .drive()
        .open_upload("a.txt", "text/plain", b"abc")
        .await
        .unwrap();
    assert_eq!(opened.missing_parts, vec![1]);
    let body = fake.last().json();
    assert_eq!(
        body["sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(body["size"], 3);
    assert_eq!(body["name"], "a.txt");
}


const DOC: &str = "6f1c2b8e-1d2a-4c3b-9e8f-0a1b2c3d4e5f";
const REV: &str = "11111111-2222-4333-8444-555555555555";
const PROPOSAL: &str = "22222222-3333-4444-8555-666666666666";
const USER: &str = "1ecce4e3-bc87-441d-b374-ea29bab88da8";

fn document() -> DocumentId {
    serde_json::from_value(json!(DOC)).unwrap()
}

fn proposal() -> DocumentProposalId {
    serde_json::from_value(json!(PROPOSAL)).unwrap()
}

fn reviewed(status: &str) -> serde_json::Value {
    json!({ "proposal": {
        "id": PROPOSAL, "document_id": DOC, "base_revision_id": REV, "proposed_revision_id": REV,
        "proposer": USER, "actor_kind": "agent", "status": status, "created_at": "t"
    }})
}

#[tokio::test]
async fn an_accept_posts_an_empty_review_to_its_route() {
    let fake = FakeInstance::start(|_| FakeResponse::json(200, &reviewed("accepted"))).await;
    let answer = fake
        .drive()
        .accept_proposal(&document(), &proposal())
        .await
        .unwrap();
    assert_eq!(answer.proposal.status, "accepted");
    let sent = fake.last();
    assert_eq!(sent.method, "POST");
    assert_eq!(
        sent.path(),
        format!("/api/v1/documents/{DOC}/proposals/{PROPOSAL}/accept")
    );
    assert_eq!(sent.json(), json!({}));
}

#[tokio::test]
async fn a_reject_carries_its_note() {
    let fake = FakeInstance::start(|_| FakeResponse::json(200, &reviewed("rejected"))).await;
    let drive = fake.drive();
    drive
        .reject_proposal(&document(), &proposal(), Some("not now"))
        .await
        .unwrap();
    let sent = fake.last();
    assert_eq!(
        sent.path(),
        format!("/api/v1/documents/{DOC}/proposals/{PROPOSAL}/reject")
    );
    assert_eq!(sent.json(), json!({ "note": "not now" }));
    drive
        .reject_proposal(&document(), &proposal(), None)
        .await
        .unwrap();
    assert_eq!(fake.last().json(), json!({}));
}

#[tokio::test]
async fn a_review_of_a_missing_proposal_is_not_found() {
    let fake = FakeInstance::start(|_| FakeResponse::json(404, &json!({}))).await;
    let refused = fake
        .drive()
        .accept_proposal(&document(), &proposal())
        .await
        .unwrap_err();
    assert!(matches!(refused, DriveError::NotFound { .. }));
}

#[tokio::test]
async fn a_proposal_reads_with_its_changes() {
    let fake = FakeInstance::start(|_| {
        let mut body = reviewed("open");
        body["lines"] = json!(["n1:abcd1234| Hello"]);
        body["changes"] =
            json!([{ "node": "n1", "kind": "changed", "before": "Hola", "after": "Hello" }]);
        FakeResponse::json(200, &body)
    })
    .await;
    let detail = fake
        .drive()
        .proposal(&document(), &proposal())
        .await
        .unwrap();
    assert_eq!(detail.changes.len(), 1);
    assert_eq!(
        fake.last().path(),
        format!("/api/v1/documents/{DOC}/proposals/{PROPOSAL}")
    );
}

fn live_body() -> Vec<u8> {
    let opened = json!({
        "document_id": DOC, "proposal_id": PROPOSAL, "status": "open", "proposer_id": USER,
        "base_revision_id": REV, "proposed_revision_id": REV
    });
    format!(
        ": keep-alive\n\nevent: document.live.ready\ndata: {{}}\n\nevent: document.collab.update\nid: s1:4\ndata: {{}}\n\nevent: document.proposal.opened\r\ndata: {opened}\r\n\r\nevent: document.live.closed\ndata: {{\"document_id\":\"{DOC}\"}}\n\n"
    )
    .into_bytes()
}

#[tokio::test]
async fn the_live_channel_hands_on_proposal_events_and_ends_when_closed() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::bytes(200, live_body()).header("Content-Type", "text/event-stream")
    })
    .await;
    let mut live = fake.drive().live(&document()).unwrap();
    let event = live.next().await.unwrap();
    assert!(matches!(event, DocumentLiveEvent::ProposalOpened { .. }));
    assert!(live.next().await.is_none());
    let sent = fake.last();
    assert_eq!(sent.path(), format!("/api/v1/documents/{DOC}/live"));
    assert_eq!(sent.header("accept"), Some("text/event-stream"));
    assert_eq!(fake.requests().len(), 1);
}

#[tokio::test]
async fn a_refused_live_channel_ends_the_stream() {
    let fake = FakeInstance::start(|_| FakeResponse::json(403, &json!({}))).await;
    let mut live = fake.drive().live(&document()).unwrap();
    assert!(live.next().await.is_none());
}

#[tokio::test]
async fn a_dropped_live_channel_reopens_from_the_last_event_id() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::bytes(
            200,
            b"event: document.collab.update\nid: s1:7\ndata: {}\n\n".to_vec(),
        )
        .header("Content-Type", "text/event-stream")
    })
    .await;
    let live = fake.drive().live(&document()).unwrap();
    eventually("the channel is opened again", || fake.requests().len() >= 2).await;
    assert_eq!(fake.requests()[0].header("last-event-id"), None);
    assert_eq!(fake.requests()[1].header("last-event-id"), Some("s1:7"));
    drop(live);
}
