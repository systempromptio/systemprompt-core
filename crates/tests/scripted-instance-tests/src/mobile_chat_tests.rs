//! What a chat needs of the instance beyond the session routes: a `Remote`
//! start references only completed uploads, a held call's custom event is
//! served with its structure, and an event appended to a running session's
//! log reaches a later connection after its cursor.

use chrono::Utc;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use systemprompt_identifiers::MessageId;
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::{AgUiEvent, AgUiEventBuilder, CustomPayload, GenericCustomPayload};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::documents::client::{DriveUpload, OpenUploadRequest};
use systemprompt_models::documents::content_hash;
use systemprompt_models::sessions::{
    ApprovalRequestedPayload, ExecutionMode, SessionState, StartRemoteSessionRequest, TurnIndex,
    WorkspaceSource,
};
use systemprompt_scripted_instance::{ScriptedInstance, SessionScript};

use crate::mobile_fixture::{Phone, agent, approval, route, summary};

fn start(upload_ids: Vec<String>) -> StartRemoteSessionRequest {
    StartRemoteSessionRequest {
        model: None,
        effort: None,
        approval: None,
        message_id: MessageId::generate(),
        agent: Some(agent()),
        resume_agent: None,
        prompt: "Summarise this".to_owned(),
        workspace: WorkspaceSource::UploadedBundle { upload_ids },
        context: Vec::new(),
        activate: Vec::new(),
    }
}

#[tokio::test]
async fn a_remote_start_references_only_completed_uploads() {
    let bytes = b"a photo".to_vec();
    let instance = ScriptedInstance::builder()
        .attachment_limits(AttachmentLimits {
            max_bytes: 1024,
            allowed_types: vec!["image/*".to_owned()],
        })
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let held: DriveUpload = phone
        .call(Method::POST, ApiPaths::UPLOADS)
        .json(&OpenUploadRequest {
            name: "photo.png".to_owned(),
            mime: "image/png".to_owned(),
            size: 7,
            sha256: content_hash(&bytes).as_str().to_owned(),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = held.upload_id.as_str().to_owned();

    let open = phone
        .call(Method::POST, ApiPaths::SESSIONS_REMOTE)
        .json(&start(vec![id.clone()]))
        .send()
        .await
        .unwrap();
    phone
        .call(
            Method::PUT,
            &route(ApiPaths::UPLOAD_PART_ROUTE, "upload_id", &id).replace("{part}", "1"),
        )
        .body(bytes)
        .send()
        .await
        .unwrap();
    phone
        .call(
            Method::POST,
            &route(ApiPaths::UPLOAD_COMPLETE_ROUTE, "upload_id", &id),
        )
        .send()
        .await
        .unwrap();
    let completed = phone
        .call(Method::POST, ApiPaths::SESSIONS_REMOTE)
        .json(&start(vec![id]))
        .send()
        .await
        .unwrap();
    let unknown = phone
        .call(Method::POST, ApiPaths::SESSIONS_REMOTE)
        .json(&start(vec!["upload-unknown".to_owned()]))
        .send()
        .await
        .unwrap();

    assert_eq!(
        open.status(),
        StatusCode::CONFLICT,
        "an open upload is refused"
    );
    assert_eq!(completed.status(), StatusCode::OK);
    assert_eq!(unknown.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_held_call_is_served_with_its_structure_and_appended_events_follow_the_cursor() {
    let view = approval(15);
    let held = summary(ExecutionMode::Remote, SessionState::AwaitingApproval, 0);
    let context_id = held.context_id.clone();
    let requested = AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
            name: "approval_requested".to_owned(),
            value: json!(ApprovalRequestedPayload {
                approval: view.clone()
            }),
        })),
    };
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(held).event(TurnIndex(0), requested))
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let stream = route(
        ApiPaths::SESSION_STREAM_ROUTE,
        "context_id",
        context_id.as_str(),
    );

    let first = phone
        .call(Method::GET, &stream)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let appended = instance.append_event(
        &context_id,
        TurnIndex(1),
        AgUiEventBuilder::step_started("resume"),
    );
    let later = phone
        .call(Method::GET, &stream)
        .header("last-event-id", "0")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    let data = first
        .lines()
        .find_map(|line| line.strip_prefix("data:"))
        .expect("the held call was served");
    let served: Value = serde_json::from_str(data.trim()).unwrap();
    assert_eq!(served["event"]["name"], "approval_requested");
    assert_eq!(
        served["event"]["value"]["approval"]["call_id"],
        view.call_id.as_str()
    );
    assert_eq!(served["event"]["value"]["approval"]["tool"], view.tool);
    assert!(appended);
    assert!(later.contains("id: 1"), "{later}");
    assert!(!later.contains("id: 0"), "{later}");
}
