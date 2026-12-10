//! A `Remote` session's turn ending: a route-started session is released when
//! its role ends a turn holding no call, frees its place under both caps,
//! and re-launches on its next message with the engine session and data root
//! its last turn left; a schedule-started session completes with its turn; a
//! role that ends a turn while holding a call keeps its slot and the log says
//! why; a steer that arrives while the turn is being released re-launches
//! once; a steer the role never took re-launches once and is recorded once;
//! two messages for one released session re-launch it once and both reach a
//! role; a cancel racing a re-launch ends the session; a released session
//! whose state is gone fails and is never started blank; session grants
//! outlive a release and expire when the session ends; a re-launch runs on
//! the model and effort level its start chose; and a start naming a blank
//! model is refused.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use http::StatusCode;
use serde_json::{Value, json};
use systemprompt_agent_runs::remote::{SessionDirs, SessionGrants, StartOrigin};
use systemprompt_database::DbPool;
use systemprompt_identifiers::engine::SessionId as EngineSessionId;
use systemprompt_identifiers::{AgentName, ContextId, MessageId, ModelId, ScheduledJobId, UserId};
use systemprompt_models::ai::EffortLevel;
use systemprompt_models::sessions::{
    REMOTE_NODE_AT_LIMIT, REMOTE_STATE_LOST, RemoteRoleControl, StartRemoteSessionRequest,
    WorkspaceSource,
};
use systemprompt_test_fixtures::seed_admin_credential;
use tokio::sync::Notify;

use super::common::{empty_get, json_post, setup_ctx};
use super::routes_remote_sessions::{
    Mount, Remote, Script, Transcript, bound, mount_with, pending_call, send, session_state,
    start_body, started,
};

pub(super) async fn until_state(
    remote: &Remote,
    owner: &UserId,
    context_id: &str,
    want: &str,
) -> Result<()> {
    let mut state = Value::Null;
    for _ in 0..200 {
        state = session_state(remote, owner, context_id).await?;
        if state == want {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    anyhow::bail!("the session is {state}, not {want}")
}

pub(super) async fn until_launched(remote: &Remote, count: usize) -> Result<()> {
    for _ in 0..200 {
        if remote.launches.lock().expect("launches").len() >= count {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    anyhow::bail!("the role was not launched {count} times")
}

pub(super) async fn until_idle(remote: &Remote) -> Result<()> {
    for _ in 0..200 {
        let launched = remote
            .launches
            .lock()
            .expect("launches")
            .iter()
            .filter(|launch| !launch.failed)
            .count();
        if remote.ends.lock().expect("ends").len() >= launched {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    anyhow::bail!("a launched role never ended")
}

pub(super) fn steer(text: &str) -> Value {
    steer_keyed(text, &MessageId::generate())
}

pub(super) fn steer_keyed(text: &str, message_id: &MessageId) -> Value {
    json!({ "command": { "kind": "steer", "message_id": message_id.as_str(), "text": text } })
}

pub(super) async fn control(
    remote: &Remote,
    owner: &UserId,
    context_id: &str,
    body: Value,
) -> Result<(StatusCode, Value)> {
    send(
        remote.sessions_as(owner),
        json_post(&format!("/{context_id}/control"), body),
        &mut Transcript(Vec::new()),
    )
    .await
}

fn dirs_of(remote: &Remote, context_id: &str) -> Result<SessionDirs> {
    let context_id = ContextId::try_new(context_id)?;
    Ok(SessionDirs::under(remote.config.session_root(&context_id)))
}

pub(super) fn turning(per_user: u32) -> Mount {
    Mount {
        per_user: Some(per_user),
        script: Script::TurnEnd,
        ..Mount::default()
    }
}

async fn user_turns(pool: &DbPool, context_id: &str) -> Result<Vec<i32>> {
    let turns = sqlx::query_scalar::<_, i32>(
        "SELECT turn FROM session_events WHERE context_id = $1 \
         AND event_type = 'TEXT_MESSAGE_START' AND event::text LIKE '%\"user\"%' ORDER BY seq",
    )
    .bind(context_id)
    .fetch_all(pool.write_pool().as_ref())
    .await?;
    Ok(turns)
}

pub(super) async fn events_like(pool: &DbPool, context_id: &str, pattern: &str) -> Result<i64> {
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM session_events WHERE context_id = $1 AND event::text LIKE $2",
    )
    .bind(context_id)
    .bind(format!("%{pattern}%"))
    .fetch_one(pool.write_pool().as_ref())
    .await?;
    Ok(count)
}

async fn live_grants(pool: &DbPool, context_id: &str) -> Result<i64> {
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM session_tool_grants WHERE context_id = $1 \
         AND (expires_at IS NULL OR expires_at > NOW())",
    )
    .bind(context_id)
    .fetch_one(pool.write_pool().as_ref())
    .await?;
    Ok(count)
}

#[tokio::test]
async fn a_third_chat_opens_once_earlier_turns_have_ended() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-third")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let mut log = Transcript(Vec::new());
    let first = started(&remote, &owner, &mut log).await?;
    let second = started(&remote, &owner, &mut log).await?;
    until_state(&remote, &owner, &first, "released").await?;
    until_state(&remote, &owner, &second, "released").await?;
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "released sessions hold no place under the per-user cap: {body}"
    );
    Ok(())
}

#[tokio::test]
async fn a_released_session_relaunches_with_its_earlier_context() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-relaunch")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let dirs = dirs_of(&remote, &context_id)?;
    assert!(
        dirs.released_marker().exists(),
        "a released session is marked"
    );
    let recorded = std::fs::read_to_string(dirs.engine_session())?;
    let engine_session = EngineSessionId::parse(recorded.trim())?;

    let (status, body) = control(&remote, &owner, &context_id, steer("Now run the tests")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 2).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    let launches = remote.launches.lock().expect("launches").clone();
    assert_eq!(launches.len(), 2);
    assert_eq!(
        launches[0].resume, None,
        "a first start opens a new engine session"
    );
    assert_eq!(
        launches[1].resume.as_ref(),
        Some(&engine_session),
        "the re-launch re-opens the engine session its last turn ran in"
    );
    assert_eq!(launches[1].data_root, launches[0].data_root);
    assert!(launches[1].data_kept, "the data root of turn 1 is kept");
    assert_eq!(launches[1].prompt, "Now run the tests");
    assert_eq!(
        user_turns(&pool, &context_id).await?,
        vec![1, 2],
        "each user message is recorded under its own turn"
    );
    Ok(())
}

#[tokio::test]
async fn a_released_session_relaunches_on_the_model_and_effort_its_start_chose() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-model")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let mut log = Transcript(Vec::new());
    let mut body = start_body();
    body["model"] = json!("  claude-test-model ");
    body["effort"] = json!(" high ");
    let (status, started) = send(
        remote.sessions_as(&owner),
        json_post("/remote", body),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    let context_id = started["context_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    until_state(&remote, &owner, &context_id, "released").await?;

    let (status, body) = control(&remote, &owner, &context_id, steer("And once more")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 2).await?;

    let launches = remote.launches.lock().expect("launches").clone();
    let chosen = Some(ModelId::new("claude-test-model"));
    assert_eq!(
        launches[0].model, chosen,
        "the start runs on the trimmed model"
    );
    assert!(launches[1].resume.is_some());
    assert_eq!(
        launches[1].model, chosen,
        "the re-launch runs on the model the start chose"
    );
    let level = Some(EffortLevel::new("high"));
    assert_eq!(
        launches[0].effort, level,
        "the start takes the trimmed level"
    );
    assert_eq!(
        launches[1].effort, level,
        "the re-launch takes the effort level the start chose"
    );
    Ok(())
}

#[tokio::test]
async fn a_start_naming_a_blank_model_is_refused() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-blank-model")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let mut log = Transcript(Vec::new());
    let mut body = start_body();
    body["model"] = json!("   ");
    let (status, refused) = send(
        remote.sessions_as(&owner),
        json_post("/remote", body),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(remote.launches.lock().expect("launches").is_empty());
    Ok(())
}

#[tokio::test]
async fn a_schedule_started_session_ends_with_its_turn() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-schedule")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let schedule_id = ScheduledJobId::new(uuid::Uuid::new_v4().to_string());
    let response = remote
        .handler
        .start(
            &owner,
            StartRemoteSessionRequest {
                model: None,
                effort: None,
                approval: None,
                message_id: MessageId::generate(),
                agent: Some(AgentName::new("developer_agent")),
                resume_agent: None,
                prompt: "Summarise the night".to_owned(),
                workspace: WorkspaceSource::None,
                context: Vec::new(),
                activate: Vec::new(),
            },
            SessionGrants::OwnerDecides,
            StartOrigin::Schedule(schedule_id.clone()),
        )
        .await?;
    let context_id = response.context_id.as_str().to_owned();
    until_state(&remote, &owner, &context_id, "completed").await?;
    let (_, detail) = send(
        remote.sessions_as(&owner),
        empty_get(&format!("/{context_id}")),
        &mut Transcript(Vec::new()),
    )
    .await?;
    assert_eq!(
        detail["summary"]["provenance"],
        json!({ "kind": "schedule", "schedule_id": schedule_id.as_str() }),
        "{detail}"
    );
    let (status, body) = control(&remote, &owner, &context_id, steer("And again")).await?;
    assert!(
        !status.is_success(),
        "a completed session is not re-launched: {status} {body}"
    );
    assert_eq!(remote.launches.lock().expect("launches").len(), 1);
    assert_eq!(
        session_state(&remote, &owner, &context_id).await?,
        "completed"
    );
    Ok(())
}

#[tokio::test]
async fn a_turn_awaiting_approval_keeps_its_role() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-held")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            per_node: Some(1),
            script: Script::HoldThroughTurnEnd,
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    pending_call(&remote, &owner, &mut log).await?;
    for _ in 0..200 {
        if events_like(&pool, &context_id, "Still holding the call.").await? > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        events_like(&pool, &context_id, "Still holding the call.").await?,
        1,
        "the line after the turn's end was read, so the turn's end was too"
    );
    assert_eq!(
        session_state(&remote, &owner, &context_id).await?,
        "awaiting_approval"
    );
    assert_eq!(
        events_like(&pool, &context_id, "role_turn_end_while_held").await?,
        1,
        "the log says why the turn did not end"
    );
    assert!(
        remote.ends.lock().expect("ends").is_empty(),
        "the role holding a call is not finished"
    );
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(
        body["error_key"], REMOTE_NODE_AT_LIMIT,
        "the node slot is still taken: {body}"
    );
    Ok(())
}

#[tokio::test]
async fn a_steer_during_release_relaunches() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-race")
        .await?
        .user_id;
    let gate = Arc::new(Notify::new());
    let remote = mount_with(
        &pool,
        Mount {
            gate: Some(Arc::clone(&gate)),
            ..turning(2)
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    for _ in 0..200 {
        if !remote.ends.lock().expect("ends").is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        remote.ends.lock().expect("ends").len(),
        1,
        "the pump is waiting for the role whose turn ended"
    );
    let (status, body) = control(&remote, &owner, &context_id, steer("One more thing")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    gate.notify_one();
    until_launched(&remote, 2).await?;
    until_idle(&remote).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let launches = remote.launches.lock().expect("launches").clone();
    assert_eq!(launches.len(), 2, "exactly one re-launch");
    assert_eq!(launches[1].prompt, "One more thing");
    assert!(launches[1].resume.is_some());
    assert_eq!(user_turns(&pool, &context_id).await?, vec![1, 2]);
    Ok(())
}

#[tokio::test]
async fn a_released_session_whose_directory_is_gone_fails_honestly() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-lost")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    std::fs::remove_dir_all(&dirs_of(&remote, &context_id)?.data)?;

    let (status, body) = control(&remote, &owner, &context_id, steer("Carry on")).await?;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error_key"], REMOTE_STATE_LOST, "{body}");
    assert_eq!(session_state(&remote, &owner, &context_id).await?, "failed");
    let why = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM session_events WHERE context_id = $1 \
         AND event_type = 'RUN_ERROR' AND event::text LIKE '%remote_state_lost%'",
    )
    .bind(&context_id)
    .fetch_one(pool.write_pool().as_ref())
    .await?;
    assert_eq!(why, 1, "the session records why it could not resume");
    assert_eq!(
        remote.launches.lock().expect("launches").len(),
        1,
        "no blank role is started under the old context"
    );
    Ok(())
}

#[tokio::test]
async fn session_grants_survive_release_and_expire_at_end() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-grants")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            script: Script::AskThenTurnEnd,
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    let call = pending_call(&remote, &owner, &mut log).await?;
    let (status, decided) = send(
        remote.approvals_as(&owner),
        json_post(
            &format!("/{call}/decision"),
            bound(&remote, &owner, &call, "allow_for_session").await?,
        ),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{decided}");
    until_state(&remote, &owner, &context_id, "released").await?;
    assert_eq!(
        live_grants(&pool, &context_id).await?,
        1,
        "a released session keeps its grants"
    );

    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        json!({ "command": { "kind": "cancel" } }),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_state(&remote, &owner, &context_id, "cancelled").await?;
    assert_eq!(
        live_grants(&pool, &context_id).await?,
        0,
        "an ended session's grants expire"
    );
    Ok(())
}

fn steered_texts(remote: &Remote) -> Vec<String> {
    remote
        .replies
        .lock()
        .expect("replies")
        .iter()
        .filter_map(|control| match control {
            RemoteRoleControl::Steer { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_steer_the_role_never_took_relaunches_once_and_is_recorded_once() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-unabsorbed")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            script: Script::LeaveFirstSteer,
            ..turning(2)
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    let (status, body) = control(&remote, &owner, &context_id, steer("Late steer")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 2).await?;
    until_idle(&remote).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    assert_eq!(
        steered_texts(&remote),
        vec!["Late steer".to_owned()],
        "the steer reached the first role, which ended its turn without taking it"
    );
    let launches = remote.launches.lock().expect("launches").clone();
    assert_eq!(launches.len(), 2, "exactly one re-launch");
    assert_eq!(launches[1].prompt, "Late steer");
    assert!(launches[1].resume.is_some());
    assert_eq!(
        events_like(&pool, &context_id, "Late steer").await?,
        1,
        "the steer is recorded once, when it was forwarded"
    );
    assert_eq!(
        user_turns(&pool, &context_id).await?,
        vec![1, 1],
        "no second user message is recorded for the re-launch"
    );
    Ok(())
}

#[tokio::test]
async fn two_messages_for_a_released_session_relaunch_it_once() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-gate")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            script: Script::TakeSteerOnResume,
            ..turning(2)
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    let (first, second) = tokio::join!(
        control(&remote, &owner, &context_id, steer("First message")),
        control(&remote, &owner, &context_id, steer("Second message")),
    );
    let ((first, first_body), (second, second_body)) = (first?, second?);
    assert_eq!(first, StatusCode::ACCEPTED, "{first_body}");
    assert_eq!(second, StatusCode::ACCEPTED, "{second_body}");
    until_launched(&remote, 2).await?;
    until_idle(&remote).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    let launches = remote.launches.lock().expect("launches").clone();
    assert_eq!(launches.len(), 2, "one re-launch for two messages");
    let mut reached = steered_texts(&remote);
    reached.push(launches[1].prompt.clone());
    reached.sort();
    assert_eq!(
        reached,
        vec!["First message".to_owned(), "Second message".to_owned()],
        "both messages reach the re-launched role"
    );
    for text in ["First message", "Second message"] {
        assert_eq!(events_like(&pool, &context_id, text).await?, 1, "{text}");
    }
    assert_eq!(user_turns(&pool, &context_id).await?, vec![1, 2, 2]);
    Ok(())
}

#[tokio::test]
async fn a_cancel_racing_a_relaunch_ends_the_session() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-release-cancel-race")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    let (steered, cancelled) = tokio::join!(
        control(&remote, &owner, &context_id, steer("Keep going")),
        control(
            &remote,
            &owner,
            &context_id,
            json!({ "command": { "kind": "cancel" } }),
        ),
    );
    let ((steered, steered_body), (cancelled, cancelled_body)) = (steered?, cancelled?);
    assert_eq!(cancelled, StatusCode::ACCEPTED, "{cancelled_body}");
    assert!(
        steered == StatusCode::ACCEPTED || steered == StatusCode::CONFLICT,
        "a steer after the cancel is refused, never lost: {steered} {steered_body}"
    );
    until_state(&remote, &owner, &context_id, "cancelled").await?;
    until_idle(&remote).await?;
    assert_eq!(
        session_state(&remote, &owner, &context_id).await?,
        "cancelled",
        "an accepted cancel is never ignored"
    );
    assert_eq!(live_grants(&pool, &context_id).await?, 0);
    Ok(())
}
