//! [`DocumentLiveEvent::from_personal_frame`]: the document events a
//! person's own AG-UI stream carries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::json;
use systemprompt_models::documents::client::DocumentLiveEvent;

const DOC: &str = "6f1c2b8e-1d2a-4c3b-9e8f-0a1b2c3d4e5f";
const USER: &str = "1ecce4e3-bc87-441d-b374-ea29bab88da8";
const GRANTEE: &str = "2ecce4e3-bc87-441d-b374-ea29bab88da9";
const REQUEST: &str = "44444444-5555-4666-8777-888888888888";
const AT: &str = "2026-12-08T10:00:00Z";

fn custom(name: &str, value: &serde_json::Value) -> String {
    json!({ "type": "CUSTOM", "timestamp": AT, "name": name, "value": value }).to_string()
}

#[test]
fn an_access_request_on_the_personal_stream_decodes() {
    let frame = custom(
        "document.access_requested",
        &json!({
            "document_id": DOC, "document_name": "Plan", "request_id": REQUEST,
            "requester_user_id": USER, "requester_display": "Ada", "level": "view"
        }),
    );
    let event = DocumentLiveEvent::from_personal_frame(&frame);
    let Some(DocumentLiveEvent::AccessRequested {
        request_id, actor, ..
    }) = &event
    else {
        panic!("expected an access request, got {event:?}");
    };
    assert_eq!(request_id.to_string(), REQUEST);
    assert_eq!(actor.to_string(), USER);
}

#[test]
fn a_share_on_the_personal_stream_decodes() {
    let frame = custom(
        "document.shared",
        &json!({
            "document_id": DOC, "document_name": "Plan", "recipient_user_id": GRANTEE,
            "subject_kind": "user", "subject_value": GRANTEE, "level": "edit", "by": USER,
            "shared_by": "Ada", "v": 1
        }),
    );
    let event = DocumentLiveEvent::from_personal_frame(&frame);
    let Some(DocumentLiveEvent::Shared {
        document_id,
        grantee,
        ..
    }) = &event
    else {
        panic!("expected a share, got {event:?}");
    };
    assert_eq!(document_id.to_string(), DOC);
    assert_eq!(grantee.to_string(), GRANTEE);
}

#[test]
fn non_document_events_on_the_personal_stream_are_skipped() {
    let run_started = json!({
        "type": "RUN_STARTED", "timestamp": AT, "threadId": "t", "runId": "r"
    })
    .to_string();
    let other_custom = custom("skill_loaded", &json!({ "skill": "x" }));
    let drive_hint = custom("document.drive.changed", &json!({ "v": 1 }));
    let unknown_document = custom("document.live.ready", &json!({}));
    let bad_payload = custom("document.shared", &json!({ "document_id": DOC }));
    for frame in [
        run_started.as_str(),
        other_custom.as_str(),
        drive_hint.as_str(),
        unknown_document.as_str(),
        bad_payload.as_str(),
        "not json",
        "",
    ] {
        assert_eq!(
            DocumentLiveEvent::from_personal_frame(frame),
            None,
            "{frame}"
        );
    }
}
