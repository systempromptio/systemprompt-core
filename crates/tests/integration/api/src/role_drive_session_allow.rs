//! A remote role's Drive write is allowed once only: an allow for the
//! session of one is refused `SessionAllowUnavailable` and the call stays
//! pending, its view offers no session allow, and after an allow once of a
//! write to one document the same tool on another document is held again,
//! answered by no standing grant.

use anyhow::Result;
use serde_json::Value;
use systemprompt_agent_runs::SessionsError;
use systemprompt_governance::policy::{ApprovalStatus, args_digest};
use systemprompt_identifiers::{CallId, ContextId, DocumentId, UserId};
use systemprompt_models::sessions::{ApprovalDecision, DriveWrite, ENGINE_SERVER};
use systemprompt_traits::{HeldCallAdmission, HeldCallRefusal};

use super::role_held_calls::{Ledger, Sent, decide_with, hold_with, ledger, send, session};

fn trash() -> DriveWrite {
    DriveWrite::Trash {
        document_id: DocumentId::generate(),
    }
}

async fn held_write(
    state: &Ledger,
    (owner, context_id): (&UserId, &ContextId),
    write: &DriveWrite,
) -> Result<(CallId, Value)> {
    let input = serde_json::to_value(write)?;
    let call = hold_with(state, (owner, context_id), Some(&write.target()), &input).await?;
    Ok((call, input))
}

async fn status_of(state: &Ledger, call: &CallId) -> Result<ApprovalStatus> {
    Ok(state
        .store
        .find(call)
        .await?
        .ok_or_else(|| anyhow::anyhow!("held call {call} is gone"))?
        .status)
}

#[tokio::test]
async fn a_session_allow_of_a_drive_write_is_refused_and_the_call_stays_pending() -> Result<()> {
    let (state, owner) = ledger("drive-session-allow").await?;
    let context_id = session(&state, &owner).await?;
    let write = trash();
    let (call, input) = held_write(&state, (&owner, &context_id), &write).await?;

    let view = state.decider.approvals().view(&owner, &call).await?;
    assert!(!view.session_allow, "the view offers no session allow");

    let refused = state
        .decider
        .decide(
            &owner,
            &call,
            &ApprovalDecision::AllowForSession,
            Some(&args_digest(&input)),
        )
        .await;
    assert!(
        matches!(refused, Err(SessionsError::SessionAllowUnavailable(ref id)) if *id == call),
        "{refused:?}"
    );
    assert_eq!(status_of(&state, &call).await?, ApprovalStatus::Pending);
    let pending = state.decider.approvals().pending(&owner).await?;
    assert!(
        pending.approvals.iter().any(|view| view.call_id == call),
        "the held write is still asked"
    );
    Ok(())
}

#[tokio::test]
async fn an_allow_once_of_one_document_leaves_the_same_tool_on_another_held() -> Result<()> {
    let (state, owner) = ledger("drive-allow-once").await?;
    let context_id = session(&state, &owner).await?;
    let first = trash();
    let (allowed, input) = held_write(&state, (&owner, &context_id), &first).await?;
    decide_with(&state, (&owner, &allowed), ApprovalDecision::Allow, &input).await?;
    assert_eq!(status_of(&state, &allowed).await?, ApprovalStatus::Approved);

    let second = trash();
    let (next, _) = held_write(&state, (&owner, &context_id), &second).await?;
    let request = state
        .store
        .find(&next)
        .await?
        .ok_or_else(|| anyhow::anyhow!("held call {next} is gone"))?;
    assert!(
        !state
            .decider
            .granted(&context_id, &owner, &request, Some(&second.target()))
            .await?,
        "no grant answers a later write"
    );
    assert_eq!(status_of(&state, &next).await?, ApprovalStatus::Pending);

    let unasked = Sent {
        context_id: &context_id,
        owner: &owner,
        call_id: None,
        server: ENGINE_SERVER,
        tool: second.tool(),
        arguments: serde_json::to_value(&second)?,
    };
    assert_eq!(
        send(&state, unasked).await?,
        HeldCallAdmission::Refused(HeldCallRefusal::Missing),
        "a Drive write is never admitted by a standing grant"
    );
    Ok(())
}
