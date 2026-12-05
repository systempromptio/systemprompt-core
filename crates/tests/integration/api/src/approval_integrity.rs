//! A held call's allow admits only when the approval decider recorded and
//! sealed it for the call's own requester, inside its window, for the input
//! that was held: an allow decided on a clock an hour behind, so past its
//! window, is refused `approval_expired` and stays unspent; another user, an
//! administrator included, cannot decide the call; a row set to approved by raw
//! SQL is refused by the table, and one that also carries plausible marker,
//! window and seal columns is not spendable; an allow sent without an input
//! hash admits only the held input; an allow is spent once. A caller with no
//! session is held through the same ledger: its retry rejoins the pending call,
//! an allow admits it once and a later call is held again.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{TimeDelta, Utc};
use serde_json::json;
use systemprompt_agent_runs::SessionsError;
use systemprompt_agent_runs::approvals::DecisionClock;
use systemprompt_governance::policy::args_digest;
use systemprompt_identifiers::{CallId, McpServerId, McpToolName};
use systemprompt_models::sessions::{ApprovalDecision, ApprovalOutcome};
use systemprompt_test_fixtures::seed_admin_credential;
use systemprompt_traits::{
    HeldCallAdmission, HeldCallLedger, HeldCallRefusal, HoldOutcome, HoldRequest,
};

use super::role_held_calls::{
    Ledger, SERVER, Sent, TOOL, arguments, decide, held, ledger, named, refused, send, session,
};

#[tokio::test]
async fn an_allow_past_its_window_is_refused_and_stays_unspent() -> Result<()> {
    let (state, owner) = ledger("integrity-expired").await?;
    let an_hour_ago: DecisionClock = Arc::new(|| Utc::now() - TimeDelta::hours(1));
    let earlier = state.deciding_at(an_hour_ago)?;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;
    assert_eq!(
        decide(&earlier, &owner, &call, ApprovalDecision::Allow).await?,
        ApprovalOutcome::Allowed,
        "decided an hour ago, so its fifteen-minute window has ended"
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        refused(HeldCallRefusal::Expired)
    );
    assert!(
        !consumed(&state, &call).await?,
        "the expired allow was not spent"
    );
    Ok(())
}

#[tokio::test]
async fn another_user_or_an_administrator_cannot_decide_a_held_call() -> Result<()> {
    let (state, owner) = ledger("integrity-decider").await?;
    let admin = seed_admin_credential(&state.pool, "integrity-decider-admin")
        .await?
        .user_id;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;
    let digest = args_digest(&arguments());
    for decision in [
        ApprovalDecision::Allow,
        ApprovalDecision::AllowForSession,
        ApprovalDecision::Deny { feedback: None },
    ] {
        let answer = state
            .decider
            .decide(&admin, &call, &decision, Some(&digest))
            .await;
        assert!(
            matches!(answer, Err(SessionsError::ApprovalNotFound(_))),
            "an administrator's {decision:?} on another user's held call is refused"
        );
    }
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        refused(HeldCallRefusal::NotAllowed),
        "the held call is still pending"
    );
    Ok(())
}

#[tokio::test]
async fn a_row_set_to_approved_by_raw_sql_is_not_spendable() -> Result<()> {
    let (state, owner) = ledger("integrity-raw").await?;
    let admin = seed_admin_credential(&state.pool, "integrity-raw-admin")
        .await?
        .user_id;
    let context_id = session(&state, &owner).await?;
    let write = state.pool.write_pool();

    let bare = held(&state, &owner, &context_id).await?;
    let refused_by_table = sqlx::query(
        "UPDATE approval_requests SET status = 'approved', approver_id = requested_by, \
         decided_at = NOW() WHERE call_id = $1",
    )
    .bind(bare.as_str())
    .execute(write.as_ref())
    .await;
    assert!(
        refused_by_table.is_err(),
        "the CHECK refuses an unsealed allow"
    );

    let forged = held(&state, &owner, &context_id).await?;
    sqlx::query(
        "UPDATE approval_requests SET status = 'approved', approver_id = requested_by, \
         decided_at = date_trunc('milliseconds', NOW()), \
         allow_admits_until = NOW() + INTERVAL '15 minutes', \
         decision_marker = 'approval_decider', decision_seal = $2 WHERE call_id = $1",
    )
    .bind(forged.as_str())
    .bind("0".repeat(64))
    .execute(write.as_ref())
    .await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &forged)).await?,
        refused(HeldCallRefusal::Unsealed)
    );
    assert!(
        !consumed(&state, &forged).await?,
        "the forged allow was not spent"
    );

    let other_decider = held(&state, &owner, &context_id).await?;
    sqlx::query(
        "UPDATE approval_requests SET status = 'approved', approver_id = $2, decided_at = NOW(), \
         allow_admits_until = NOW() + INTERVAL '15 minutes', \
         decision_marker = 'approval_decider', decision_seal = $3 WHERE call_id = $1",
    )
    .bind(other_decider.as_str())
    .bind(admin.as_str())
    .bind("0".repeat(64))
    .execute(write.as_ref())
    .await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &other_decider)).await?,
        refused(HeldCallRefusal::OtherDecider)
    );
    assert!(
        !consumed(&state, &other_decider).await?,
        "the allow recorded for another decider was not spent"
    );
    Ok(())
}

pub(super) async fn consumed(state: &Ledger, call: &CallId) -> Result<bool> {
    Ok(state
        .decider
        .approvals()
        .links()
        .find_held(call)
        .await?
        .context("the held call")?
        .consumed)
}

#[tokio::test]
async fn an_allow_without_an_input_hash_admits_only_the_held_input() -> Result<()> {
    let (state, owner) = ledger("integrity-unhashed").await?;
    let context_id = session(&state, &owner).await?;

    let wrong = held(&state, &owner, &context_id).await?;
    let changed = args_digest(&json!({ "title": "all-hands" }));
    let refused_hash = state
        .decider
        .decide(&owner, &wrong, &ApprovalDecision::Allow, Some(&changed))
        .await;
    assert!(
        matches!(refused_hash, Err(SessionsError::ApprovalInputChanged(_))),
        "an allow naming another input's hash is refused"
    );

    let call = held(&state, &owner, &context_id).await?;
    let recorded = state
        .decider
        .decide(&owner, &call, &ApprovalDecision::Allow, None)
        .await?;
    assert_eq!(recorded.outcome, ApprovalOutcome::Allowed);
    let other_input = Sent {
        arguments: json!({ "title": "all-hands" }),
        ..named(&context_id, &owner, &call)
    };
    assert_eq!(
        send(&state, other_input).await?,
        refused(HeldCallRefusal::OtherArguments)
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        HeldCallAdmission::Spent
    );
    Ok(())
}

#[tokio::test]
async fn an_allow_is_spent_once() -> Result<()> {
    let (state, owner) = ledger("integrity-double").await?;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;
    decide(&state, &owner, &call, ApprovalDecision::Allow).await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        HeldCallAdmission::Spent
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        refused(HeldCallRefusal::Spent)
    );
    Ok(())
}

#[tokio::test]
async fn a_caller_with_no_session_is_held_until_its_owner_allows_once() -> Result<()> {
    let (state, owner) = ledger("integrity-caller").await?;
    let intruder = seed_admin_credential(&state.pool, "integrity-caller-admin")
        .await?
        .user_id;
    let server = McpServerId::new(SERVER);
    let tool = McpToolName::new(TOOL);
    let input = arguments();
    let request = HoldRequest {
        owner: &owner,
        server: &server,
        tool: &tool,
        arguments: &input,
        rule: "require_approval",
        wait: Duration::from_millis(50),
        expiry: Duration::from_secs(900),
    };
    let ledger = &state.held;
    let hold = || async move {
        ledger
            .hold(request)
            .await
            .map_err(|error| anyhow::anyhow!(error))
    };
    let HoldOutcome::Pending(call) = hold().await? else {
        anyhow::bail!("a new held call is pending");
    };
    assert_eq!(
        hold().await?,
        HoldOutcome::Pending(call.clone()),
        "a retry with the same input rejoins the pending call"
    );
    let digest = args_digest(&input);
    assert!(matches!(
        state
            .decider
            .decide(&intruder, &call, &ApprovalDecision::Allow, Some(&digest))
            .await,
        Err(SessionsError::ApprovalNotFound(_))
    ));
    assert_eq!(
        decide(&state, &owner, &call, ApprovalDecision::Allow).await?,
        ApprovalOutcome::Allowed
    );
    assert_eq!(hold().await?, HoldOutcome::Admitted(call.clone()));
    let HoldOutcome::Pending(next) = hold().await? else {
        anyhow::bail!("the spent allow does not admit a second call");
    };
    assert_ne!(next, call, "the next call is held anew");
    Ok(())
}
