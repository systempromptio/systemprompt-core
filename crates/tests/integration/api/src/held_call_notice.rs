//! The owner of a held call is notified, and only the owner sees the notice: a
//! session's held call and a held call no session holds each raise one notice
//! addressed to the owner alone, the held call and its session are visible to
//! the owner and hidden from another user and from an administrator, and a held
//! call or session that does not exist is hidden from everyone. Allowing,
//! denying or letting the held call expire marks the owner's notice read and
//! hides the held call, while another recipient's row about the same subject
//! is left unread.

use std::time::Duration;

use anyhow::Result;
use systemprompt_agent_runs::approvals::{ApprovalLinkRepository, HeldCallVisibility};
use systemprompt_agent_runs::sessions::SessionRepository;
use systemprompt_extension::{ResourceVisibility, Visibility};
use systemprompt_identifiers::{CallId, ContextId, McpServerId, McpToolName, UserId};
use systemprompt_models::notifications::{APPROVAL_SUBJECT, SESSION_SUBJECT, SubjectRef};
use systemprompt_models::sessions::ApprovalDecision;
use systemprompt_test_fixtures::{seed_admin_credential, seed_user_row};
use systemprompt_traits::{HeldCallLedger, HoldOutcome, HoldRequest};

use super::role_held_calls::{Ledger, SERVER, TOOL, arguments, decide, held, ledger, session};

const SEEN: Visibility = Visibility::Visible {
    excerpt_allowed: true,
};

fn visibility(state: &Ledger) -> HeldCallVisibility {
    HeldCallVisibility::new(
        ApprovalLinkRepository::new(&state.pool),
        SessionRepository::new(&state.pool),
    )
}

async fn sees(state: &Ledger, kind: &str, id: &str, reader: &UserId) -> Result<Visibility> {
    Ok(visibility(state)
        .visible(&SubjectRef::new(kind, id), reader)
        .await?)
}

async fn other_user(state: &Ledger, label: &str) -> Result<UserId> {
    let user = UserId::new(format!("user-{}", uuid::Uuid::new_v4()));
    seed_user_row(
        &state.pool,
        &user,
        &format!("{label}-{}@example.test", user.as_str()),
    )
    .await?;
    Ok(user)
}

async fn notices_naming(state: &Ledger, call: &CallId, user: &UserId) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM event_outbox WHERE consumer = 'notifications' \
         AND position($1 in fact::text) > 0 AND position($2 in fact::text) > 0",
    )
    .bind(call.as_str())
    .bind(user.as_str())
    .fetch_one(state.pool.write_pool().as_ref())
    .await?)
}

async fn delivered(state: &Ledger, recipient: &UserId, call: &CallId) -> Result<String> {
    let subjects = serde_json::json!([{ "kind": APPROVAL_SUBJECT, "id": call.as_str() }]);
    let key = uuid::Uuid::new_v4().to_string();
    Ok(sqlx::query_scalar(
        "INSERT INTO notifications (recipient_user_id, kind, actor_user_id, actor_is_agent, \
         subjects, attention, attention_reason, action, coalesce_key, first_event_at, \
         last_event_at, outbox_id) VALUES ($1, 'session.approval_requested', $1, false, \
         $2::jsonb, 'human', 'direct', '{}'::jsonb, $3, now(), now(), $3) RETURNING id::text",
    )
    .bind(recipient.as_str())
    .bind(subjects.to_string())
    .bind(key)
    .fetch_one(state.pool.write_pool().as_ref())
    .await?)
}

async fn is_read(state: &Ledger, id: &str) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT read_at IS NOT NULL FROM notifications WHERE id = $1::uuid")
            .bind(id)
            .fetch_one(state.pool.write_pool().as_ref())
            .await?,
    )
}

#[tokio::test]
async fn the_owner_alone_is_notified_of_and_sees_a_session_held_call() -> Result<()> {
    let (state, owner) = ledger("notice-owner").await?;
    let other = other_user(&state, "notice-owner-other").await?;
    let admin = seed_admin_credential(&state.pool, "notice-owner-admin")
        .await?
        .user_id;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;

    assert_eq!(notices_naming(&state, &call, &owner).await?, 1);
    assert_eq!(notices_naming(&state, &call, &other).await?, 0);
    assert_eq!(notices_naming(&state, &call, &admin).await?, 0);
    assert_eq!(
        sees(&state, APPROVAL_SUBJECT, call.as_str(), &owner).await?,
        SEEN
    );
    assert_eq!(
        sees(&state, SESSION_SUBJECT, context_id.as_str(), &owner).await?,
        SEEN
    );
    for reader in [&other, &admin] {
        assert_eq!(
            sees(&state, APPROVAL_SUBJECT, call.as_str(), reader).await?,
            Visibility::Hidden,
            "another user's held call is hidden"
        );
        assert_eq!(
            sees(&state, SESSION_SUBJECT, context_id.as_str(), reader).await?,
            Visibility::Hidden,
            "another user's session is hidden"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_notice_clears_on_allow_and_on_deny_for_its_recipient_only() -> Result<()> {
    let (state, owner) = ledger("notice-decided").await?;
    let other = other_user(&state, "notice-decided-other").await?;
    let context_id = session(&state, &owner).await?;
    for decision in [
        ApprovalDecision::Allow,
        ApprovalDecision::Deny { feedback: None },
    ] {
        let call = held(&state, &owner, &context_id).await?;
        let owners = delivered(&state, &owner, &call).await?;
        let others = delivered(&state, &other, &call).await?;

        decide(&state, &owner, &call, decision.clone()).await?;

        assert!(
            is_read(&state, &owners).await?,
            "{decision:?} clears the owner's notice"
        );
        assert!(
            !is_read(&state, &others).await?,
            "{decision:?} leaves another recipient's row unread"
        );
        assert_eq!(
            sees(&state, APPROVAL_SUBJECT, call.as_str(), &owner).await?,
            Visibility::Hidden,
            "a decided held call is no longer shown"
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_notice_clears_when_the_held_call_expires() -> Result<()> {
    let (state, owner) = ledger("notice-expired").await?;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;
    let notice = delivered(&state, &owner, &call).await?;
    sqlx::query(
        "UPDATE approval_requests SET expires_at = NOW() - INTERVAL '1 second' \
         WHERE call_id = $1 AND status = 'pending'",
    )
    .bind(call.as_str())
    .execute(state.pool.write_pool().as_ref())
    .await?;

    state.decider.approvals().expire_due(100).await?;

    assert!(is_read(&state, &notice).await?);
    assert_eq!(
        sees(&state, APPROVAL_SUBJECT, call.as_str(), &owner).await?,
        Visibility::Hidden
    );
    Ok(())
}

#[tokio::test]
async fn a_held_call_no_session_holds_is_notified_to_its_requester_alone() -> Result<()> {
    let (state, owner) = ledger("notice-sessionless").await?;
    let other = other_user(&state, "notice-sessionless-other").await?;
    let admin = seed_admin_credential(&state.pool, "notice-sessionless-admin")
        .await?
        .user_id;
    let server = McpServerId::new(SERVER);
    let tool = McpToolName::new(TOOL);
    let input = arguments();
    let outcome = state
        .held
        .hold(HoldRequest {
            owner: &owner,
            server: &server,
            tool: &tool,
            arguments: &input,
            rule: "require_approval",
            wait: Duration::from_millis(50),
            expiry: Duration::from_secs(900),
        })
        .await
        .map_err(|error| anyhow::anyhow!(error))?;
    let HoldOutcome::Pending(call) = outcome else {
        anyhow::bail!("the call is held pending");
    };

    assert_eq!(notices_naming(&state, &call, &owner).await?, 1);
    assert_eq!(notices_naming(&state, &call, &other).await?, 0);
    assert_eq!(
        sees(&state, APPROVAL_SUBJECT, call.as_str(), &owner).await?,
        SEEN
    );
    for reader in [&other, &admin] {
        assert_eq!(
            sees(&state, APPROVAL_SUBJECT, call.as_str(), reader).await?,
            Visibility::Hidden
        );
    }

    let notice = delivered(&state, &owner, &call).await?;
    decide(
        &state,
        &owner,
        &call,
        ApprovalDecision::Deny { feedback: None },
    )
    .await?;
    assert!(
        is_read(&state, &notice).await?,
        "the deny clears the requester's notice"
    );
    assert_eq!(
        sees(&state, APPROVAL_SUBJECT, call.as_str(), &owner).await?,
        Visibility::Hidden
    );
    Ok(())
}

#[tokio::test]
async fn a_held_call_or_session_that_does_not_exist_is_hidden_from_everyone() -> Result<()> {
    let (state, owner) = ledger("notice-missing").await?;
    let admin = seed_admin_credential(&state.pool, "notice-missing-admin")
        .await?
        .user_id;
    let call = CallId::new(format!("call-{}", uuid::Uuid::new_v4()));
    let context_id = ContextId::generate();
    for reader in [&owner, &admin] {
        assert_eq!(
            sees(&state, APPROVAL_SUBJECT, call.as_str(), reader).await?,
            Visibility::Hidden
        );
        assert_eq!(
            sees(&state, SESSION_SUBJECT, context_id.as_str(), reader).await?,
            Visibility::Hidden
        );
        assert_eq!(
            sees(&state, "document", call.as_str(), reader).await?,
            Visibility::Hidden,
            "a kind it does not name is hidden"
        );
    }
    Ok(())
}
