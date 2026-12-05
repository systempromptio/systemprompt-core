//! A `Remote` session whose re-launch fails keeps every message and cancel it
//! accepted: a steer waiting at a turn's end whose re-launch is refused is
//! recorded once and the session stays released with its directories and a
//! `role_relaunch_failed` run error; one whose role fails to start runs once
//! when sent again under its id; a steer forwarded to a role that ended its
//! turn without taking it waits, and runs once in the next launch with the
//! next message; a steer reaching a session that left running while its turn
//! ended is recorded; and a cancel waiting in the reserved channel of a
//! re-launch that fails ends the session cancelled.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use anyhow::Result;
use http::StatusCode;
use serde_json::json;
use systemprompt_identifiers::MessageId;
use systemprompt_test_fixtures::seed_admin_credential;
use tokio::sync::Notify;

use super::routes_remote_release::{
    control, events_like, steer, steer_keyed, turning, until_idle, until_launched, until_state,
};
use super::routes_remote_sessions::{
    Mount, Remote, ResumeFault, Script, Transcript, mount_with, started,
};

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
async fn a_waiting_steer_whose_relaunch_is_refused_stays_released_and_recorded_once() -> Result<()>
{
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
    until_idle(&remote).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let launched = remote.launches.lock().expect("launches").clone();
    assert_eq!(launched.len(), 1);
    assert!(
        launched[0].data_root.is_dir(),
        "the released session keeps its directories"
    );
    assert_eq!(
        events_like(&pool, &context_id, "Refused steer").await?,
        1,
        "a steer accepted with 202 whose re-launch never recorded it is recorded once"
    );
    assert_eq!(
        events_like(&pool, &context_id, "role_relaunch_failed").await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn a_waiting_steer_whose_role_fails_to_start_runs_once_when_sent_again() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-fault-launch")
        .await?
        .user_id;
    let gate = Arc::new(Notify::new());
    let armed = Arc::new(AtomicBool::new(true));
    let remote = mount_with(
        &pool,
        gated(&gate, Some(ResumeFault::FailOnce(Arc::clone(&armed)))),
    )?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    until_turn_ended(&remote).await?;
    let key = MessageId::generate();
    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Recorded steer", &key),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    gate.notify_one();
    until_launched(&remote, 2).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    assert_eq!(
        events_like(&pool, &context_id, "role_relaunch_failed").await?,
        1,
        "the failed start is recorded as a run error"
    );

    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Recorded steer", &key),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 3).await?;
    until_idle(&remote).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let launched = remote.launches.lock().expect("launches").clone();
    assert_eq!(launched.len(), 3, "the retry runs the waiting steer once");
    assert_eq!(launched[2].prompt, "Recorded steer");
    assert_eq!(
        events_like(&pool, &context_id, "Recorded steer").await?,
        1,
        "the steer is recorded once"
    );
    Ok(())
}

#[tokio::test]
async fn a_forwarded_steer_the_role_left_untaken_runs_once_with_the_next_message() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-fault-untaken")
        .await?
        .user_id;
    let armed = Arc::new(AtomicBool::new(true));
    let remote = mount_with(
        &pool,
        Mount {
            script: Script::LeaveFirstSteer,
            resume_fault: Some(ResumeFault::FailOnce(Arc::clone(&armed))),
            ..turning(2)
        },
    )?;
    let context_id = started(&remote, &owner, &mut Transcript(Vec::new())).await?;
    let untaken = MessageId::generate();
    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Untaken steer", &untaken),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 2).await?;
    until_state(&remote, &owner, &context_id, "released").await?;

    let (status, body) = control(&remote, &owner, &context_id, steer("Next steer")).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    until_launched(&remote, 3).await?;
    until_idle(&remote).await?;
    until_state(&remote, &owner, &context_id, "released").await?;
    let launched = remote.launches.lock().expect("launches").clone();
    assert_eq!(launched[2].prompt, "Untaken steer\n\nNext steer");
    assert_eq!(events_like(&pool, &context_id, "Untaken steer").await?, 1);

    let (status, body) = control(
        &remote,
        &owner,
        &context_id,
        steer_keyed("Untaken steer", &untaken),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(
        remote.launches.lock().expect("launches").len(),
        3,
        "a steer a role has run is taken: its retry launches nothing"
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
