//! An allow's seal covers what it admits, so a database writer without the
//! key cannot widen it: a single allow, spent or not, whose status is rewritten
//! to a session grant never stands and is not spent, and a session grant whose
//! tool is rewritten admits neither tool. A decided allow no session holds is
//! never linked to a session afterwards, and a pending call no session holds
//! is listed and shown to its owner with no session.

use std::time::Duration;

use anyhow::{Context, Result};
use systemprompt_agent_runs::SessionsError;
use systemprompt_identifiers::{CallId, McpServerId, McpToolName, UserId};
use systemprompt_models::sessions::{ApprovalDecision, ApprovalOutcome};
use systemprompt_traits::{
    HeldCallAdmission, HeldCallLedger, HeldCallRefusal, HoldOutcome, HoldRequest,
};

use super::approval_integrity::consumed;
use super::role_held_calls::{
    Ledger, SERVER, Sent, TOOL, arguments, decide, held, ledger, named, refused, send, session,
};

async fn rewrite(state: &Ledger, set: &str, call: &CallId) -> Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE approval_requests SET {set} WHERE call_id = $1"
    )))
    .bind(call.as_str())
    .execute(state.pool.write_pool().as_ref())
    .await?;
    Ok(())
}

async fn hold_sessionless(state: &Ledger, owner: &UserId) -> Result<CallId> {
    let server = McpServerId::new(SERVER);
    let tool = McpToolName::new(TOOL);
    let input = arguments();
    let outcome = state
        .held
        .hold(HoldRequest {
            owner,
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
        anyhow::bail!("a new held call is pending");
    };
    Ok(call)
}

#[tokio::test]
async fn a_single_allow_rewritten_to_a_session_grant_never_stands() -> Result<()> {
    let (state, owner) = ledger("seal-status").await?;
    let context_id = session(&state, &owner).await?;

    let unspent = held(&state, &owner, &context_id).await?;
    assert_eq!(
        decide(&state, &owner, &unspent, ApprovalDecision::Allow).await?,
        ApprovalOutcome::Allowed
    );
    let spent = held(&state, &owner, &context_id).await?;
    decide(&state, &owner, &spent, ApprovalDecision::Allow).await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &spent)).await?,
        HeldCallAdmission::Spent
    );

    for call in [&unspent, &spent] {
        rewrite(&state, "status = 'allowed_for_session'", call).await?;
    }
    let unnamed = Sent {
        call_id: None,
        ..named(&context_id, &owner, &unspent)
    };
    assert_eq!(
        send(&state, unnamed).await?,
        refused(HeldCallRefusal::Missing),
        "neither rewritten allow is a standing grant"
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &unspent)).await?,
        refused(HeldCallRefusal::Unsealed)
    );
    assert!(
        !consumed(&state, &unspent).await?,
        "the rewritten allow was not spent"
    );
    Ok(())
}

#[tokio::test]
async fn a_session_grant_rewritten_to_another_tool_admits_neither() -> Result<()> {
    let (state, owner) = ledger("seal-tool").await?;
    let context_id = session(&state, &owner).await?;
    let grant = held(&state, &owner, &context_id).await?;
    assert_eq!(
        decide(&state, &owner, &grant, ApprovalDecision::AllowForSession).await?,
        ApprovalOutcome::AllowedForSession
    );
    rewrite(&state, "mcp_tool = 'delete_event'", &grant).await?;
    for tool in ["delete_event", TOOL] {
        let unnamed = Sent {
            call_id: None,
            tool,
            ..named(&context_id, &owner, &grant)
        };
        assert_eq!(
            send(&state, unnamed).await?,
            refused(HeldCallRefusal::Missing),
            "the rewritten grant admits no call to {tool}"
        );
    }
    let renamed = Sent {
        tool: "delete_event",
        ..named(&context_id, &owner, &grant)
    };
    assert_eq!(
        send(&state, renamed).await?,
        refused(HeldCallRefusal::Unsealed)
    );
    assert!(
        !consumed(&state, &grant).await?,
        "the rewritten grant was not spent"
    );
    Ok(())
}

#[tokio::test]
async fn a_decided_allow_no_session_holds_is_never_linked_to_a_session() -> Result<()> {
    let (state, owner) = ledger("seal-link").await?;
    let call = hold_sessionless(&state, &owner).await?;
    assert_eq!(
        decide(&state, &owner, &call, ApprovalDecision::Allow).await?,
        ApprovalOutcome::Allowed
    );
    let context_id = session(&state, &owner).await?;
    let linked = state
        .decider
        .approvals()
        .record_requested(&context_id, &call, None)
        .await;
    assert!(
        matches!(linked, Err(SessionsError::ApprovalHeldElsewhere(_))),
        "a decided call is not moved into a session"
    );
    let row = state
        .decider
        .approvals()
        .links()
        .find_held(&call)
        .await?
        .context("the held call")?;
    assert_eq!(row.context_id, None);
    Ok(())
}

#[tokio::test]
async fn a_pending_call_no_session_holds_is_listed_and_shown_to_its_owner() -> Result<()> {
    let (state, owner) = ledger("seal-sessionless-view").await?;
    let call = hold_sessionless(&state, &owner).await?;
    let approvals = state.decider.approvals();
    let pending = approvals.pending(&owner).await?;
    let listed = pending
        .approvals
        .iter()
        .find(|view| view.call_id == call)
        .context("the call is in its owner's pending list")?;
    assert_eq!(listed.session, None);
    let shown = approvals.view(&owner, &call).await?;
    assert_eq!(shown.call_id, call);
    assert_eq!(shown.session, None);
    Ok(())
}
