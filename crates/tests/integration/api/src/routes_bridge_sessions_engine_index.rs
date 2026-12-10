//! A device reads the index of its own sessions
//! (`GET /v1/bridge/sessions/engine`) on the real gateway mount: per record,
//! the latest project and session row change of each row id since the latest
//! baseline, the project first, a row deleted since left out, and nothing of
//! a message; another device of the same user reads an empty index.

use anyhow::Result;
use axum::http::{Method, StatusCode};
use chrono::Utc;
use serde_json::{Value, json};
use systemprompt_identifiers::{AgentName, ContextId, DeviceId};
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{
    DeviceEngineIndex, EngineChangedPayload, ExecutionMode, PublishBatch, SessionCursor,
    SessionCustomEvent, SessionEvent, SessionOpenedPayload, SessionProvenance, TurnIndex,
};
use systemprompt_test_fixtures::seed_bridge_credential;

use super::routes_bridge_sessions_device::{as_device, enrol, events_path, mounted, send};

fn custom_at(seq: u64, custom: &SessionCustomEvent) -> SessionEvent {
    let generic: GenericCustomPayload =
        serde_json::from_value(serde_json::to_value(custom).expect("custom")).expect("generic");
    SessionEvent {
        seq: SessionCursor(seq),
        turn: TurnIndex(0),
        event: AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(generic)),
        },
    }
}

fn row(kind: &str, id: &str, title: &str) -> Value {
    json!({ "change": kind, "row": { "id": id, "title": title } })
}

fn changed(change: Value, baseline: bool) -> EngineChangedPayload {
    EngineChangedPayload {
        change: Some(change),
        baseline,
    }
}

fn log_of(device_id: &DeviceId) -> String {
    let opened = SessionCustomEvent::SessionOpened(SessionOpenedPayload {
        mode: ExecutionMode::Unrestricted,
        provenance: SessionProvenance::Device {
            device_id: device_id.clone(),
        },
        agent: Some(AgentName::new("developer")),
    });
    let changes = [
        changed(
            row("session_updated", "ses_old", "before the baseline"),
            true,
        ),
        changed(row("project_updated", "prj_1", "project"), true),
        changed(row("session_updated", "ses_root", "first title"), false),
        changed(row("message_updated", "msg_1", "a message"), false),
        changed(row("session_created", "ses_child", "child"), false),
        changed(row("session_created", "ses_gone", "gone"), false),
        changed(
            json!({ "change": "session_deleted", "row": { "id": "ses_gone" } }),
            false,
        ),
        changed(row("session_updated", "ses_root", "latest title"), false),
    ];
    let mut events = vec![custom_at(0, &opened)];
    for (seq, change) in (1..).zip(changes) {
        events.push(custom_at(seq, &SessionCustomEvent::EngineChanged(change)));
    }
    serde_json::to_string(&PublishBatch { events }).expect("batch")
}

#[tokio::test]
async fn a_device_reads_the_rows_of_its_own_sessions() -> Result<()> {
    let (app, pool, _ctx) = mounted().await?;
    let user = seed_bridge_credential(&pool, "device-index@example.invalid").await?;
    let device = enrol(&app, user.jwt.as_str(), "laptop").await?;
    let other = enrol(&app, user.jwt.as_str(), "desktop").await?;
    let context_id = ContextId::generate();
    let headers = as_device(user.jwt.as_str(), &device);

    let (status, ack) = send(
        &app,
        Method::POST,
        &events_path(&context_id),
        &headers,
        log_of(&device.device_id),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{ack}");

    let index = ApiPaths::BRIDGE_SESSION_ENGINE_INDEX;
    let (status, read) = send(&app, Method::GET, index, &headers, String::new()).await?;
    assert_eq!(status, StatusCode::OK, "{read}");
    let read: DeviceEngineIndex = serde_json::from_value(read)?;
    assert_eq!(read.sessions.len(), 1);
    assert_eq!(read.sessions[0].context_id, context_id);
    assert_eq!(
        read.sessions[0].changes,
        vec![
            changed(row("project_updated", "prj_1", "project"), false),
            changed(row("session_created", "ses_child", "child"), false),
            changed(row("session_updated", "ses_root", "latest title"), false),
        ]
    );

    let (status, elsewhere) = send(
        &app,
        Method::GET,
        index,
        &as_device(user.jwt.as_str(), &other),
        String::new(),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{elsewhere}");
    let elsewhere: DeviceEngineIndex = serde_json::from_value(elsewhere)?;
    assert!(elsewhere.sessions.is_empty());
    Ok(())
}
