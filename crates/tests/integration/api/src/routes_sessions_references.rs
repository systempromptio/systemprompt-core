//! What a session references is the fold of its `references_recorded`
//! events: served on the session's detail and on its own route in the order
//! first recorded, sent whole to a reader that opens the stream fresh, and
//! never to another user.

use anyhow::Result;
use chrono::Utc;
use http::StatusCode;
use serde_json::{Value, json};
use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{SessionState, TurnIndex};
use systemprompt_test_fixtures::seed_admin_credential;
use tower::ServiceExt;

use super::common::setup_ctx;
use super::routes_sessions::{Sessions, mount, remote_session, stream_text, text_events};

fn recorded(references: Value) -> AgUiEvent {
    AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
            name: "references_recorded".to_owned(),
            value: json!({ "references": references }),
        })),
    }
}

async fn finished_with(
    state: &Sessions,
    context_id: &ContextId,
    events: Vec<AgUiEvent>,
) -> Result<()> {
    state
        .sessions
        .append_next(context_id, TurnIndex(0), events)
        .await?;
    state
        .sessions
        .update_state(context_id, SessionState::Completed)
        .await?;
    Ok(())
}

async fn read(app: axum::Router, uri: &str) -> Result<(StatusCode, Value)> {
    let resp = app
        .oneshot(
            http::Request::builder()
                .uri(uri)
                .body(axum::body::Body::empty())?,
        )
        .await?;
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await?;
    Ok((
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    ))
}

#[tokio::test]
async fn the_references_of_a_session_are_served_folded_in_first_seen_order() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-references-fold")
        .await?
        .user_id;
    let other = seed_admin_credential(&pool, "sessions-references-fold-other")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let mut events = text_events("m-1", &["three things"]);
    events.push(recorded(json!([
        {"kind": "document", "id": "d-1", "title": "Draft", "relation": "attached"},
    ])));
    events.push(recorded(json!([
        {"kind": "crm_contact", "id": "c-1", "title": "Ada", "relation": "read"},
        {"kind": "document", "id": "d-1", "title": "Plan", "relation": "changed"},
    ])));
    events.push(recorded(json!([
        {"kind": "artifact", "id": "art-1", "title": "Notes", "relation": "made"},
        {"kind": "Not A Kind", "id": "x"},
    ])));
    finished_with(&state, &context_id, events).await?;
    let expected = json!([
        {"kind": "document", "id": "d-1", "title": "Plan", "relation": "changed"},
        {"kind": "crm_contact", "id": "c-1", "title": "Ada", "relation": "read"},
        {"kind": "artifact", "id": "art-1", "title": "Notes", "relation": "made"},
    ]);

    let (status, listed) = read(
        state.sessions_as(&owner),
        &format!("/{context_id}/references"),
    )
    .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, expected);

    let (status, detail) = read(state.sessions_as(&owner), &format!("/{context_id}")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["references"], expected);

    let fresh = stream_text(
        state.sessions_as(&owner),
        &format!("/{context_id}/stream"),
        None,
    )
    .await?;
    let replayed: Vec<&str> = fresh
        .lines()
        .filter(|line| line.starts_with("data:") && line.contains("references_recorded"))
        .collect();
    assert_eq!(replayed.len(), 1, "sent whole, once: {fresh}");
    assert!(
        replayed[0].contains("art-1") && replayed[0].contains("Plan"),
        "{fresh}"
    );

    let (status, _) = read(
        state.sessions_as(&other),
        &format!("/{context_id}/references"),
    )
    .await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "another user's session");
    Ok(())
}

#[tokio::test]
async fn a_session_that_references_nothing_serves_an_empty_list_and_replays_none() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-references-none")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    finished_with(&state, &context_id, text_events("m-1", &["nothing"])).await?;

    let (status, listed) = read(
        state.sessions_as(&owner),
        &format!("/{context_id}/references"),
    )
    .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([]));
    let fresh = stream_text(
        state.sessions_as(&owner),
        &format!("/{context_id}/stream"),
        None,
    )
    .await?;
    assert!(!fresh.contains("references_recorded"), "{fresh}");
    Ok(())
}
