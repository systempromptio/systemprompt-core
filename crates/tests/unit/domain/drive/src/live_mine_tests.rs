use serde_json::json;
use systemprompt_models::documents::client::DocumentLiveEvent;

use crate::support::{FakeInstance, FakeResponse};

const DOC: &str = "6f1c2b8e-1d2a-4c3b-9e8f-0a1b2c3d4e5f";
const USER: &str = "1ecce4e3-bc87-441d-b374-ea29bab88da8";
const GRANTEE: &str = "2ecce4e3-bc87-441d-b374-ea29bab88da9";
const REQUEST: &str = "44444444-5555-4666-8777-888888888888";
const AT: &str = "2026-12-08T10:00:00Z";

fn personal_body() -> Vec<u8> {
    let run = json!({ "type": "RUN_STARTED", "timestamp": AT, "threadId": "t", "runId": "r" });
    let requested = json!({
        "type": "CUSTOM", "timestamp": AT, "name": "document.access_requested",
        "value": {
            "document_id": DOC, "document_name": "Plan", "request_id": REQUEST,
            "requester_user_id": USER, "requester_display": "Ada", "level": "view"
        }
    });
    let hint = json!({
        "type": "CUSTOM", "timestamp": AT, "name": "document.drive.changed", "value": { "v": 1 }
    });
    let shared = json!({
        "type": "CUSTOM", "timestamp": AT, "name": "document.shared",
        "value": {
            "document_id": DOC, "document_name": "Plan", "recipient_user_id": GRANTEE,
            "subject_kind": "user", "subject_value": GRANTEE, "level": "edit", "by": USER,
            "shared_by": "Ada", "v": 1
        }
    });
    format!(
        ": keep-alive\n\ndata: {run}\n\ndata: {requested}\n\ndata: {hint}\n\ndata: {shared}\n\n"
    )
    .into_bytes()
}

#[tokio::test]
async fn the_personal_stream_hands_on_only_document_events() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::bytes(200, personal_body()).header("Content-Type", "text/event-stream")
    })
    .await;
    let mut mine = fake.drive().live_mine().unwrap();
    let first = mine.next().await.unwrap();
    assert!(matches!(first, DocumentLiveEvent::AccessRequested { .. }));
    let second = mine.next().await.unwrap();
    let DocumentLiveEvent::Shared { grantee, .. } = &second else {
        panic!("expected a share, got {second:?}");
    };
    assert_eq!(grantee.to_string(), GRANTEE);
    let sent = &fake.requests()[0];
    assert_eq!(sent.path(), "/api/v1/stream/agui");
    assert_eq!(sent.header("accept"), Some("text/event-stream"));
}

#[tokio::test]
async fn a_refused_personal_stream_ends() {
    let fake = FakeInstance::start(|_| FakeResponse::json(403, &json!({}))).await;
    let mut mine = fake.drive().live_mine().unwrap();
    assert!(mine.next().await.is_none());
}
