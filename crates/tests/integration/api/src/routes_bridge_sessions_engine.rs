//! A device reads back the engine changes of a session it publishes
//! (`GET /v1/bridge/sessions/{context_id}/engine`) on the real gateway mount:
//! the read starts at the latest baseline and keeps log order, and another
//! device of the same user is refused as if the session were absent (400
//! `publish_unopened`), exactly as its upload is.

use anyhow::Result;
use axum::http::{Method, StatusCode};
use chrono::Utc;
use serde_json::json;
use systemprompt_identifiers::{AgentName, ContextId, DeviceId};
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{
    EngineChangedPayload, EngineChanges, ExecutionMode, PublishBatch, SessionCursor,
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

fn change(n: u64, baseline: bool) -> EngineChangedPayload {
    EngineChangedPayload {
        change: Some(json!({ "n": n })),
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
    let mut events = vec![custom_at(0, &opened)];
    for (seq, baseline) in [(1, true), (2, false), (3, true), (4, false), (5, false)] {
        let changed = SessionCustomEvent::EngineChanged(change(seq, baseline));
        events.push(custom_at(seq, &changed));
    }
    serde_json::to_string(&PublishBatch { events }).expect("batch")
}

fn engine_path(context_id: &ContextId) -> String {
    ApiPaths::BRIDGE_SESSION_ENGINE_ROUTE.replace("{context_id}", context_id.as_str())
}

#[tokio::test]
async fn a_device_reads_its_engine_changes_from_the_latest_baseline() -> Result<()> {
    let (app, pool, _ctx) = mounted().await?;
    let user = seed_bridge_credential(&pool, "device-engine@example.invalid").await?;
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

    let (status, read) = send(
        &app,
        Method::GET,
        &engine_path(&context_id),
        &headers,
        String::new(),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{read}");
    let read: EngineChanges = serde_json::from_value(read)?;
    assert_eq!(
        read.changes,
        vec![change(3, true), change(4, false), change(5, false)]
    );

    let (status, refused) = send(
        &app,
        Method::GET,
        &engine_path(&context_id),
        &as_device(user.jwt.as_str(), &other),
        String::new(),
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(
        refused.to_string().contains("publish_unopened"),
        "{refused}"
    );

    let (status, absent) = send(
        &app,
        Method::GET,
        &engine_path(&ContextId::generate()),
        &headers,
        String::new(),
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{absent}");
    assert!(absent.to_string().contains("publish_unopened"), "{absent}");
    Ok(())
}
