//! A reader that opens a session's stream fresh is replayed one
//! `artifact_updated` per artifact after the open snapshot: the newest
//! version with its body, redacted and owner-checked as a streamed event is,
//! at most `ARTIFACT_REPLAY_LIMIT` of them, never a body over
//! `ARTIFACT_BODY_CAP_BYTES`, and never a second copy of an event the
//! stream sends after the cursor.

use anyhow::Result;
use chrono::Utc;
use http::StatusCode;
use serde_json::{Value, json};
use systemprompt_agent_runs::sessions::ARTIFACT_REPLAY_LIMIT;
use systemprompt_identifiers::{ContextId, MessageId};
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, MessageRole, TextMessageStartPayload,
};
use systemprompt_models::sessions::{ARTIFACT_BODY_CAP_BYTES, SessionState, TurnIndex};
use systemprompt_test_fixtures::seed_admin_credential;
use tower::ServiceExt;

use super::common::setup_ctx;
use super::routes_sessions::{
    Sessions, event_ids, mount, remote_session, stream_text, text_events,
};

const SECRET: &str = "sk-live-0123456789";

fn artifact(id: &str, version: u32, body: Option<Value>) -> AgUiEvent {
    let mut value = json!({
        "artifact_id": id,
        "kind": "document",
        "title": format!("{id} v{version}"),
        "version": version,
    });
    if let (Some(body), Some(fields)) = (body, value.as_object_mut()) {
        fields.insert("body".to_owned(), body);
    }
    AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
            name: "artifact_updated".to_owned(),
            value,
        })),
    }
}

fn artifact_lines<'a>(text: &'a str, needle: &str) -> Vec<&'a str> {
    text.lines()
        .filter(|line| line.starts_with("data:") && line.contains("artifact_updated"))
        .filter(|line| line.contains(needle))
        .collect()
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

#[tokio::test]
async fn a_late_reader_receives_an_earlier_artifacts_body() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-artifact-late")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let mut events = text_events("m-1", &["made it"]);
    events.push(artifact("art-1", 1, None));
    events.push(artifact(
        "art-1",
        1,
        Some(json!({"text": "the first body"})),
    ));
    finished_with(&state, &context_id, events).await?;

    let fresh = stream_text(
        state.sessions_as(&owner),
        &format!("/{context_id}/stream"),
        None,
    )
    .await?;
    let replayed = artifact_lines(&fresh, "art-1");
    assert_eq!(replayed.len(), 1, "one event per artifact: {fresh}");
    assert!(replayed[0].contains("the first body"), "{fresh}");
    let snapshot = fresh.find("MESSAGES_SNAPSHOT").unwrap_or(usize::MAX);
    let body = fresh.find("the first body").unwrap_or(0);
    assert!(snapshot < body, "the replay follows the snapshot: {fresh}");
    let ids = event_ids(&fresh);
    assert!(ids.windows(2).all(|pair| pair[0] <= pair[1]), "{fresh}");
    assert_eq!(
        ids.first(),
        ids.last(),
        "replayed at the snapshot's cursor: {fresh}"
    );
    Ok(())
}

#[tokio::test]
async fn a_replayed_artifact_is_owner_checked_and_redacted_like_a_streamed_one() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-artifact-visible")
        .await?
        .user_id;
    let other = seed_admin_credential(&pool, "sessions-artifact-visible-other")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let mut events = text_events("m-1", &["two artifacts"]);
    events.push(artifact(
        "art-plain",
        1,
        Some(json!({"text": "plain body"})),
    ));
    events.push(artifact(
        "art-secret",
        1,
        Some(json!({"text": "keyed", "api_key": SECRET})),
    ));
    finished_with(&state, &context_id, events).await?;
    let uri = format!("/{context_id}/stream");

    let fresh = stream_text(state.sessions_as(&owner), &uri, None).await?;
    let resumed = stream_text(state.sessions_as(&owner), &uri, Some("0")).await?;
    assert!(fresh.contains("plain body"), "{fresh}");
    assert_eq!(artifact_lines(&fresh, "art-secret").len(), 1, "{fresh}");
    assert!(!fresh.contains(SECRET), "a replay is redacted: {fresh}");
    assert!(fresh.contains("[REDACTED]"), "{fresh}");
    assert!(
        !resumed.contains(SECRET),
        "as the streamed event is: {resumed}"
    );

    let resp = state
        .sessions_as(&other)
        .oneshot(
            http::Request::builder()
                .uri(&uri)
                .body(axum::body::Body::empty())?,
        )
        .await?;
    assert_eq!(
        resp.status(),
        StatusCode::NOT_FOUND,
        "a non-owner is replayed nothing"
    );
    Ok(())
}

#[tokio::test]
async fn the_replay_holds_the_newest_artifacts_up_to_its_bound() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-artifact-bound")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let mut events = text_events("m-1", &["many"]);
    let over = ARTIFACT_REPLAY_LIMIT + 3;
    events.extend((0..over).map(|n| artifact(&format!("bulk-{n:03}"), 1, None)));
    events.push(artifact(
        "bulk-000",
        2,
        Some(json!({"text": "second version"})),
    ));
    events.push(artifact("bulk-000", 2, None));
    finished_with(&state, &context_id, events).await?;

    let fresh = stream_text(
        state.sessions_as(&owner),
        &format!("/{context_id}/stream"),
        None,
    )
    .await?;
    assert_eq!(
        artifact_lines(&fresh, "bulk-").len(),
        ARTIFACT_REPLAY_LIMIT,
        "{fresh}"
    );
    let newest = artifact_lines(&fresh, "bulk-000");
    assert_eq!(newest.len(), 1, "{fresh}");
    assert!(
        newest[0].contains("second version"),
        "the bodied newest version: {fresh}"
    );
    for dropped in 1..=3 {
        assert!(
            artifact_lines(&fresh, &format!("bulk-{dropped:03}")).is_empty(),
            "the oldest artifacts fall outside the bound: {fresh}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_artifact_updated_after_the_cursor_is_sent_once_per_version() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-artifact-live")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let mut events = text_events("m-1", &["before"]);
    events.push(artifact("art-1", 1, Some(json!({"text": "version one"}))));
    events.push(AgUiEvent::TextMessageStart {
        timestamp: Utc::now(),
        payload: TextMessageStartPayload {
            message_id: MessageId::new("m-open"),
            role: MessageRole::Assistant,
        },
    });
    events.push(artifact("art-1", 2, Some(json!({"text": "version two"}))));
    finished_with(&state, &context_id, events).await?;
    let uri = format!("/{context_id}/stream");

    let fresh = stream_text(state.sessions_as(&owner), &uri, None).await?;
    assert_eq!(artifact_lines(&fresh, "version one").len(), 1, "{fresh}");
    assert_eq!(artifact_lines(&fresh, "version two").len(), 1, "{fresh}");
    let one = fresh.find("version one").unwrap_or(usize::MAX);
    let two = fresh.find("version two").unwrap_or(0);
    assert!(
        one < two,
        "the replay precedes what the stream sends after it: {fresh}"
    );

    let resumed = stream_text(state.sessions_as(&owner), &uri, Some("0")).await?;
    assert_eq!(
        artifact_lines(&resumed, "art-1").len(),
        2,
        "a resumed reader is replayed nothing: {resumed}"
    );
    Ok(())
}

#[tokio::test]
async fn a_logged_body_over_the_cap_is_replayed_as_its_reference() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-artifact-over-cap")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let oversize = "x".repeat(ARTIFACT_BODY_CAP_BYTES + 1);
    let mut events = text_events("m-1", &["made it"]);
    events.push(artifact("art-big", 1, None));
    events.push(artifact("art-big", 1, Some(json!({"text": oversize}))));
    events.push(artifact("art-only-big", 1, Some(json!({"text": oversize}))));
    finished_with(&state, &context_id, events).await?;

    let fresh = stream_text(
        state.sessions_as(&owner),
        &format!("/{context_id}/stream"),
        None,
    )
    .await?;
    let referenced = artifact_lines(&fresh, "art-big");
    assert_eq!(referenced.len(), 1, "the reference replays once");
    assert!(
        referenced[0].len() < ARTIFACT_BODY_CAP_BYTES,
        "the over-cap body is not replayed"
    );
    assert!(
        artifact_lines(&fresh, "art-only-big").is_empty(),
        "an artifact logged only over the cap is not replayed"
    );
    Ok(())
}
