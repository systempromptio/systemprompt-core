//! A steer is keyed by its client's message id: the same id sent twice to a
//! released session is recorded once and re-launches the session once, and
//! both sends are answered `202` with that id; the same id sent again after a
//! re-launch that recorded the message and then failed is answered `202`
//! and re-runs that recorded message once (the failed start left the session
//! released and a run error in the log), without a second transcript row; a
//! retry while the message waits for its turn adds nothing to the prompt; two
//! ids are two messages. A start sent again by its owner under the same key
//! answers the first session, with no second session, launch or cap place;
//! another user's identical key starts that user's own session.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::Result;
use http::StatusCode;
use systemprompt_database::DbPool;
use systemprompt_identifiers::MessageId;
use systemprompt_test_fixtures::seed_admin_credential;
use tokio::sync::Notify;

use super::common::json_post;
use super::routes_remote_release::{control, steer_keyed, turning, until_launched, until_state};
use super::routes_remote_sessions::{Mount, ResumeFault, Transcript, mount_with, send, started};

async fn held(pool: &DbPool, context_id: &str, message_id: &MessageId) -> Result<i64> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM session_transcript WHERE context_id = $1 AND message_id = $2",
    )
    .bind(context_id)
    .bind(message_id.as_str())
    .fetch_one(pool.write_pool().as_ref())
    .await?)
}

fn launches(remote: &super::routes_remote_sessions::Remote) -> usize {
    remote.launches.lock().expect("launches").len()
}

#[tokio::test]
async fn the_same_key_twice_is_one_message_and_one_relaunch() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-key-twice")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let key = MessageId::generate();

    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Run the tests", &key),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["message_id"], key.as_str());
    until_launched(&remote, 2).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Run the tests", &key),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["message_id"], key.as_str());
    assert_eq!(launches(&remote), 2, "the retry launches nothing");
    assert_eq!(held(&pool, &context_id, &key).await?, 1);
    assert_eq!(
        super::routes_remote_release::events_like(&pool, &context_id, "Run the tests").await?,
        1,
        "the retry appends nothing to the log"
    );
    Ok(())
}

#[tokio::test]
async fn the_same_key_after_a_failed_relaunch_runs_the_recorded_message_once() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-key-failed")
        .await?
        .user_id;
    let armed = Arc::new(AtomicBool::new(true));
    let remote = mount_with(
        &pool,
        Mount {
            resume_fault: Some(ResumeFault::FailOnce(Arc::clone(&armed))),
            ..turning(2)
        },
    )?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let key = MessageId::generate();

    let (status, body) =
        control(&remote, &owner, &context_id, steer_keyed("Try again", &key)).await?;
    assert!(
        !status.is_success(),
        "the failed re-launch answers an error: {status} {body}"
    );
    assert_eq!(launches(&remote), 2, "the failed re-launch was attempted");
    until_state(&remote, &owner, &context_id, "released").await?;
    assert_eq!(
        super::routes_remote_release::events_like(&pool, &context_id, "role_relaunch_failed")
            .await?,
        1,
        "the failed start is recorded as a run error"
    );

    let (status, body) =
        control(&remote, &owner, &context_id, steer_keyed("Try again", &key)).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["message_id"], key.as_str());
    until_launched(&remote, 3).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let launched = remote.launches.lock().expect("launches").clone();
    assert_eq!(
        launched.len(),
        3,
        "the retry re-runs the recorded message once"
    );
    assert_eq!(launched[2].prompt, "Try again");
    assert_eq!(
        held(&pool, &context_id, &key).await?,
        1,
        "one transcript row"
    );
    assert_eq!(
        super::routes_remote_release::events_like(&pool, &context_id, "m-turn-3").await?,
        3,
        "the re-run turn replies once: one message's start, content and end"
    );

    let (status, _) = control(&remote, &owner, &context_id, steer_keyed("Try again", &key)).await?;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        launches(&remote),
        3,
        "a message a role ran is not run again"
    );
    Ok(())
}

#[tokio::test]
async fn the_same_key_while_its_turn_is_in_flight_launches_once() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-key-flight")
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
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    for _ in 0..200 {
        if !remote.ends.lock().expect("ends").is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let key = MessageId::generate();
    for _ in 0..2 {
        let (status, body) =
            control(&remote, &owner, &context_id, steer_keyed("Only once", &key)).await?;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }
    gate.notify_one();
    until_launched(&remote, 2).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    assert_eq!(launches(&remote), 2, "one re-launch for one message");
    assert_eq!(
        remote.launches.lock().expect("launches")[1].prompt,
        "Only once",
        "the message enters the prompt once"
    );
    assert_eq!(held(&pool, &context_id, &key).await?, 1);
    Ok(())
}

#[tokio::test]
async fn two_keys_are_two_messages() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-key-two")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(2))?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let (first, second) = (MessageId::generate(), MessageId::generate());

    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Same words", &first),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 2).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Same words", &second),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 3).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    assert_eq!(held(&pool, &context_id, &first).await?, 1);
    assert_eq!(held(&pool, &context_id, &second).await?, 1);
    assert_eq!(launches(&remote), 3);
    Ok(())
}

fn start_keyed(key: &MessageId) -> serde_json::Value {
    serde_json::json!({
        "message_id": key.as_str(),
        "agent": "developer_agent",
        "prompt": "List the workspace",
        "workspace": { "kind": "none" },
    })
}

async fn sessions_of(pool: &DbPool, owner: &systemprompt_identifiers::UserId) -> Result<i64> {
    Ok(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM session_records WHERE user_id = $1")
            .bind(owner.as_str())
            .fetch_one(pool.write_pool().as_ref())
            .await?,
    )
}

#[tokio::test]
async fn a_start_sent_again_under_its_key_answers_the_first_session() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-start-key")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(1))?;
    let key = MessageId::generate();

    let (status, first) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_keyed(&key)),
        &mut Transcript(Vec::new()),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_keyed(&key)),
        &mut Transcript(Vec::new()),
    )
    .await?;
    assert!(
        status.is_success(),
        "a retried start is not refused at the cap: {again}"
    );
    assert_eq!(
        again["context_id"], first["context_id"],
        "the first session"
    );
    assert_eq!(sessions_of(&pool, &owner).await?, 1, "no second session");
    assert_eq!(launches(&remote), 1, "no second launch");
    Ok(())
}

#[tokio::test]
async fn another_users_identical_start_key_is_another_session() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-start-key-a")
        .await?
        .user_id;
    let other = seed_admin_credential(&pool, "remote-start-key-b")
        .await?
        .user_id;
    let remote = mount_with(&pool, turning(1))?;
    let key = MessageId::generate();

    let (status, first) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_keyed(&key)),
        &mut Transcript(Vec::new()),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, theirs) = send(
        remote.sessions_as(&other),
        json_post("/remote", start_keyed(&key)),
        &mut Transcript(Vec::new()),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{theirs}");
    assert_ne!(theirs["context_id"], first["context_id"]);
    assert_eq!(sessions_of(&pool, &other).await?, 1);
    assert_eq!(launches(&remote), 2);
    Ok(())
}
