//! A `Remote` session whose re-launch fails keeps every message and cancel it
//! accepted: a steer waiting at a turn's end whose re-launch is refused before
//! the next turn is recorded is recorded once as the owner's, one whose role
//! fails after the turn is recorded is not recorded again, a steer reaching a
//! session that left running while its turn ended is recorded, and a cancel
//! waiting in the reserved channel of a re-launch that fails ends the session
//! cancelled.

use std::sync::Arc;

use anyhow::Result;
use http::StatusCode;
use serde_json::json;
use systemprompt_test_fixtures::seed_admin_credential;
use tokio::sync::Notify;

use super::routes_remote_release::{
    control, events_like, steer, turning, until_idle, until_launched, until_state,
};
use super::routes_remote_sessions::{Mount, Remote, ResumeFault, Transcript, mount_with, started};

async fn until_turn_ended(remote: &Remote) -> Result<()> {
    for _ in 0..200 {
        if !remote.ends.lock().expect("ends").is_empty() {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    anyhow::bail!("the first role never ended its turn")
}

fn gated(gate: &Arc<Notify>, resume_fault: Option<ResumeFault>) -> Mount {
    Mount {
        gate: Some(Arc::clone(gate)),
        resume_fault,
        ..turning(2)
    }
}

#[tokio::test]
async fn a_waiting_steer_whose_relaunch_is_refused_is_recorded_once() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-fault-refused")
        .await?
        .user_id;
    let gate = Arc::new(Notify::new());
    let remote = mount_with(&pool, gated(&gate, Some(ResumeFault::Unavailable)))?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_turn_ended(&remote).await?;
    let (status, body) = control(&remote, &owner, &context_id, steer("Refused steer")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    gate.notify_one();
    until_state(&remote, &owner, &context_id, "failed").await?;
    until_idle(&remote).await?;
    assert_eq!(remote.launches.lock().expect("launches").len(), 1);
    assert_eq!(
        events_like(&pool, &context_id, "Refused steer").await?,
        1,
        "a steer accepted with 202 whose re-launch never recorded it is recorded once"
    );
    Ok(())
}

#[tokio::test]
async fn a_waiting_steer_whose_role_fails_after_recording_is_not_recorded_twice() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-fault-launch")
        .await?
        .user_id;
    let gate = Arc::new(Notify::new());
    let fails = Arc::new(Notify::new());
    fails.notify_one();
    let remote = mount_with(
        &pool,
        gated(&gate, Some(ResumeFault::FailAfter(Arc::clone(&fails)))),
    )?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_turn_ended(&remote).await?;
    let (status, body) = control(&remote, &owner, &context_id, steer("Recorded steer")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    gate.notify_one();
    until_launched(&remote, 2).await?;
    until_state(&remote, &owner, &context_id, "failed").await?;
    assert_eq!(
        events_like(&pool, &context_id, "Recorded steer").await?,
        1,
        "the steer the failed re-launch recorded is not recorded again"
    );
    Ok(())
}

#[tokio::test]
async fn a_steer_for_a_session_that_left_running_is_recorded() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-fault-left")
        .await?
        .user_id;
    let gate = Arc::new(Notify::new());
    let remote = mount_with(&pool, gated(&gate, None))?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_turn_ended(&remote).await?;
    let (status, body) = control(&remote, &owner, &context_id, steer("Stranded steer")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    sqlx::query("UPDATE session_records SET state = 'completed' WHERE context_id = $1")
        .bind(&context_id)
        .execute(pool.write_pool().as_ref())
        .await?;
    gate.notify_one();
    until_idle(&remote).await?;
    for _ in 0..200 {
        if events_like(&pool, &context_id, "Stranded steer").await? > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(
        events_like(&pool, &context_id, "Stranded steer").await?,
        1,
        "a steer accepted with 202 for a session that left running is recorded"
    );
    assert_eq!(remote.launches.lock().expect("launches").len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_cancel_waiting_on_a_failed_relaunch_ends_the_session_cancelled() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-fault-cancel")
        .await?
        .user_id;
    let fails = Arc::new(Notify::new());
    let remote = mount_with(
        &pool,
        Mount {
            resume_fault: Some(ResumeFault::FailAfter(Arc::clone(&fails))),
            ..turning(2)
        },
    )?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let cancelling = async {
        until_launched(&remote, 2).await?;
        let cancelled = control(
            &remote,
            &owner,
            &context_id,
            json!({ "command": { "kind": "cancel" } }),
        )
        .await;
        fails.notify_one();
        cancelled
    };
    let (steered, cancelled) = tokio::join!(
        control(&remote, &owner, &context_id, steer("Re-launch me")),
        cancelling,
    );
    let ((steered, steered_body), (cancelled, cancelled_body)) = (steered?, cancelled?);
    assert_eq!(cancelled, StatusCode::ACCEPTED, "{cancelled_body}");
    assert!(
        !steered.is_success(),
        "the failed re-launch answers an error: {steered} {steered_body}"
    );
    until_state(&remote, &owner, &context_id, "cancelled").await?;
    Ok(())
}
