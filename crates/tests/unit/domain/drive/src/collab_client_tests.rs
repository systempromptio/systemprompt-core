use std::time::Duration;

use serde_json::json;
use systemprompt_drive::client::{
    CollabCheckpoint, CollabJoinMode, CollabLiveEvent, CollabRefusal, RejoinReason,
};
use systemprompt_identifiers::DocumentEditSessionId;
use systemprompt_models::documents::AccessLevel;

use crate::support::{DOC, FakeInstance, FakeResponse, REV, document_id};

const SESSION: &str = "0e6c3c3a-5d6b-4b8e-9f1a-2b3c4d5e6f70";

fn session() -> DocumentEditSessionId {
    DocumentEditSessionId::try_new(SESSION).unwrap()
}

fn failure(status: u16, key: &str) -> FakeResponse {
    FakeResponse::json(
        status,
        &json!({ "error_key": key, "details": "bad_block_id", "retry_after_ms": 40 }),
    )
}

#[tokio::test]
async fn a_join_posts_its_mode_and_decodes_the_snapshot() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::json(
            200,
            &json!({
                "protocol": 3, "session_id": SESSION, "snapshot_b64": "AQID", "vv": "BA==",
                "seq": 7, "head_revision": REV, "engine": "loro", "wire_version": "1.17.1",
                "model": "rich_text", "model_version": 1, "level": "edit", "peer_id": 42
            }),
        )
    })
    .await;
    let joined = fake
        .drive()
        .collab_join(&document_id(DOC), CollabJoinMode::Edit)
        .await
        .unwrap();
    let sent = fake.last();
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.path(), format!("/api/v1/documents/{DOC}/collab/join"));
    assert_eq!(sent.json(), json!({ "mode": "edit" }));
    assert_eq!(joined.snapshot, vec![1, 2, 3]);
    assert_eq!(joined.version, vec![4]);
    assert_eq!(
        (joined.peer_id, joined.seq, joined.level),
        (42, 7, AccessLevel::Edit)
    );
    assert_eq!(joined.session_id, session());
}

#[tokio::test]
async fn an_update_goes_up_as_raw_bytes_with_its_session_and_version() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::json(
            200,
            &json!({ "seq": 8, "vv": "CQ==", "missing_b64": "Cg==" }),
        )
    })
    .await;
    let applied = fake
        .drive()
        .collab_push(&document_id(DOC), &session(), Some(&[255, 1]), &[5, 6, 7])
        .await
        .unwrap();
    let sent = fake.last();
    assert_eq!(
        sent.path(),
        format!("/api/v1/documents/{DOC}/collab/updates")
    );
    assert_eq!(
        sent.header("content-type"),
        Some("application/octet-stream")
    );
    assert!(sent.target.contains(&format!("session_id={SESSION}")));
    assert!(sent.target.contains("vv=%2FwE%3D"));
    assert_eq!(sent.body, vec![5, 6, 7]);
    assert_eq!(
        (applied.seq, applied.version, applied.missing),
        (8, vec![9], Some(vec![10]))
    );
}

#[tokio::test]
async fn a_contended_update_is_typed_with_its_delay() {
    let fake = FakeInstance::start(|_| failure(429, "update_contended")).await;
    let refused = fake
        .drive()
        .collab_push(&document_id(DOC), &session(), None, &[1])
        .await;
    let Err(CollabRefusal::Contended { retry_after, .. }) = refused else {
        panic!("a 429 is contended: {refused:?}");
    };
    assert_eq!(retry_after, Duration::from_millis(40));
}

#[tokio::test]
async fn answers_that_need_a_fresh_join_name_why() {
    for (status, key, reason) in [
        (409, "session_closed", RejoinReason::SessionClosed),
        (
            409,
            "update_dependencies_missing",
            RejoinReason::DependenciesMissing,
        ),
        (400, "peer_not_assigned", RejoinReason::PeerNotAssigned),
    ] {
        let fake = FakeInstance::start(move |_| failure(status, key)).await;
        let refused = fake
            .drive()
            .collab_push(&document_id(DOC), &session(), None, &[1])
            .await;
        assert!(
            matches!(refused, Err(CollabRefusal::Rejoin { reason: got, .. }) if got == reason),
            "{key}"
        );
    }
}

#[tokio::test]
async fn a_rejected_update_carries_the_reason_and_a_403_is_revoked() {
    let fake = FakeInstance::start(|_| failure(400, "update_rejected")).await;
    let refused = fake
        .drive()
        .collab_push(&document_id(DOC), &session(), None, &[1])
        .await;
    assert!(
        matches!(refused, Err(CollabRefusal::Rejected { reason: Some(ref r), .. }) if r == "bad_block_id")
    );
    let fake = FakeInstance::start(|_| failure(403, "not_editing")).await;
    let refused = fake
        .drive()
        .collab_push(&document_id(DOC), &session(), None, &[1])
        .await;
    assert!(matches!(refused, Err(CollabRefusal::Revoked { .. })));
}

#[tokio::test]
async fn leaving_reads_the_checkpoint() {
    let fake = FakeInstance::start(|_| {
        FakeResponse::json(
            200,
            &json!({ "closed": true, "checkpoint": "committed", "checkpoint_revision": REV }),
        )
    })
    .await;
    let left = fake
        .drive()
        .collab_leave(&document_id(DOC), &session())
        .await
        .unwrap();
    assert_eq!(fake.last().json(), json!({ "session_id": SESSION }));
    assert!(left.closed);
    assert!(matches!(
        left.checkpoint,
        CollabCheckpoint::Committed(Some(_))
    ));
}

#[tokio::test]
async fn awareness_and_cursor_post_to_their_routes() {
    let fake = FakeInstance::start(|request| {
        if request.path().ends_with("/cursor") {
            FakeResponse::status(204)
        } else {
            FakeResponse::json(
                200,
                &json!({ "published": true, "expires_at": "2026-12-02T10:00:00Z" }),
            )
        }
    })
    .await;
    let state: systemprompt_models::documents::AwarenessState =
        serde_json::from_value(json!({ "color": "accent", "mode": "editing" })).unwrap();
    let posted = fake
        .drive()
        .collab_awareness(&document_id(DOC), &state)
        .await
        .unwrap();
    assert!(posted.published);
    assert_eq!(
        fake.last().path(),
        format!("/api/v1/documents/{DOC}/collab/awareness")
    );
    let cursor =
        serde_json::from_value(json!({ "block": "b1", "anchor": "AA==", "head": "AA==" })).unwrap();
    fake.drive()
        .collab_cursor(&document_id(DOC), &session(), &cursor)
        .await
        .unwrap();
    assert_eq!(fake.last().json()["cursor"]["block"], json!("b1"));
}

#[tokio::test]
async fn the_live_channel_hands_on_updates_and_ends_when_access_ends() {
    let stream = format!(
        "event: document.live.ready\ndata: {{\"document_id\":\"{DOC}\",\"seq\":3,\"replayed\":0}}\n\n\
         event: document.collab.update\nid: {SESSION}:4\ndata: {{\"document_id\":\"{DOC}\",\"edit_session_id\":\"{SESSION}\",\"seq\":4,\"update_b64\":\"AQI=\",\"author_id\":\"user-1\"}}\n\n\
         event: document.live.closed\ndata: {{\"document_id\":\"{DOC}\"}}\n\n"
    );
    let fake = FakeInstance::start(move |_| {
        FakeResponse::bytes(200, stream.clone().into_bytes())
            .header("Content-Type", "text/event-stream")
    })
    .await;
    let mut live = fake.drive().collab_live(&document_id(DOC)).unwrap();
    assert_eq!(
        live.next().await,
        Some(CollabLiveEvent::Ready {
            session: None,
            seq: Some(3)
        })
    );
    let Some(CollabLiveEvent::Update {
        seq,
        update,
        session: got,
        ..
    }) = live.next().await
    else {
        panic!("an update follows the ready mark");
    };
    assert_eq!((seq, update, got), (4, vec![1, 2], session()));
    assert_eq!(live.next().await, Some(CollabLiveEvent::Revoked));
    assert_eq!(live.next().await, None);
}
