//! A steer is keyed by its client's message id: the same id sent twice to a
//! released session is recorded once and re-launches the session once, and
//! both sends are answered `202` with that id; the same id sent again after a
//! re-launch that recorded the message and then failed is answered `202`
//! and the message stays recorded once; two ids are two messages.

use std::sync::Arc;

use anyhow::Result;
use http::StatusCode;
use systemprompt_database::DbPool;
use systemprompt_identifiers::MessageId;
use systemprompt_test_fixtures::seed_admin_credential;
use tokio::sync::Notify;

use super::routes_remote_release::{control, steer_keyed, turning, until_launched, until_state};
use super::routes_remote_sessions::{Mount, ResumeFault, Transcript, mount_with, started};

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
async fn the_same_key_after_a_failed_relaunch_is_delivered_once() -> Result<()> {
    let (pool, _ctx) = super::common::setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-key-failed")
        .await?
        .user_id;
    let fails = Arc::new(Notify::new());
    fails.notify_one();
    let remote = mount_with(
        &pool,
        Mount {
            resume_fault: Some(ResumeFault::FailAfter(Arc::clone(&fails))),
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
    until_state(&remote, &owner, &context_id, "failed").await?;
    let launched = launches(&remote);

    let (status, body) =
        control(&remote, &owner, &context_id, steer_keyed("Try again", &key)).await?;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_eq!(body["message_id"], key.as_str());
    assert_eq!(launches(&remote), launched, "the retry launches nothing");
    assert_eq!(
        held(&pool, &context_id, &key).await?,
        1,
        "the message the failed re-launch recorded is recorded once"
    );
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
