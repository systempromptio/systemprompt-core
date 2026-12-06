//! An allow for the session given to a sandbox widening.
//!
//! In a `Remote` session a widening is asked every time: an allow for the
//! session given to one is recorded as a single allow and grants nothing, and
//! no grant of the tool it names, however it was given, answers a later
//! widening. A `Sandboxed` session on a device keeps the grant it always
//! recorded.

use std::sync::Arc;

use anyhow::Result;
use serde_json::{Value, json};
use systemprompt_agent_runs::approvals::ApprovalLinkRepository;
use systemprompt_agent_runs::sessions::{NewSession, SessionRepository};
use systemprompt_agent_runs::{ApprovalDecider, ApprovalService, SessionService};
use systemprompt_database::DbPool;
use systemprompt_governance::policy::{ApprovalRepository, ApprovalRequest, NewApprovalRequest};
use systemprompt_identifiers::{
    AgentName, CallId, ContextId, DeviceId, McpServerId, McpToolName, UserId,
};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ExecutionMode, NetworkDestination, PolicyWidening,
    RemoteIsolation, SessionProvenance, WidenPolicyRequest, WorkspaceSource,
};
use systemprompt_test_fixtures::{fixture_notification_sink, seed_admin_credential};
use systemprompt_users::UserRepository;

use super::common::setup_ctx;

const TOOL: &str = "bash";

struct Approvals {
    sessions: SessionService,
    decider: ApprovalDecider,
    store: ApprovalRepository,
}

fn mount(pool: &DbPool) -> Result<Approvals> {
    let sessions = SessionService::new(SessionRepository::new(pool), None);
    let store = ApprovalRepository::new(pool.write_pool().as_ref().clone());
    let approvals = ApprovalService::new(
        sessions.clone(),
        ApprovalLinkRepository::new(pool),
        store.clone(),
        Arc::new(UserRepository::new(pool)),
        Some(fixture_notification_sink(pool)),
    )
    .sealing_with(
        systemprompt_agent_runs::approvals::DecisionSealer::from_store(
            &*systemprompt_test_fixtures::fixture_secret_store(),
        ),
    );
    Ok(Approvals {
        sessions,
        decider: ApprovalDecider::new(approvals, super::routes_sessions::permitting()?),
        store,
    })
}

async fn session(state: &Approvals, owner: &UserId, mode: ExecutionMode) -> Result<ContextId> {
    let context_id = ContextId::generate();
    let (provenance, isolation) = if mode == ExecutionMode::Remote {
        (SessionProvenance::Instance, Some(RemoteIsolation::Sandbox))
    } else {
        (
            SessionProvenance::Device {
                device_id: DeviceId::try_new(format!("dev-{context_id}"))?,
            },
            None,
        )
    };
    state
        .sessions
        .create(NewSession {
            context_id: &context_id,
            owner,
            agent: &AgentName::try_new("test-agent")?,
            mode,
            provenance: &provenance,
            isolation,
            workspace: &WorkspaceSource::None,
            node_id: None,
            model: None,
            effort: None,
        })
        .await?;
    Ok(context_id)
}

fn widening(context_id: &ContextId, call_id: &CallId) -> Result<Value> {
    Ok(serde_json::to_value(WidenPolicyRequest {
        context_id: context_id.clone(),
        call_id: call_id.clone(),
        widening: PolicyWidening::Destination(NetworkDestination {
            host: "example.test".to_owned(),
            port: 443,
        }),
    })?)
}

async fn hold(
    state: &Approvals,
    owner: &UserId,
    context_id: &ContextId,
    widens: bool,
) -> Result<ApprovalRequest> {
    let call_id = CallId::new(format!("call-{}", uuid::Uuid::new_v4()));
    let arguments = if widens {
        widening(context_id, &call_id)?
    } else {
        json!({ "command": "ls" })
    };
    let opened = state
        .store
        .open(&NewApprovalRequest {
            call_id: &call_id,
            tool_name: &McpToolName::try_new(TOOL)?,
            server_name: &McpServerId::try_new("engine")?,
            target: None,
            arguments: &arguments,
            requested_by: owner,
            session_id: None,
            trace_id: None,
            rule: "remote_session_ask",
            expires_in_seconds: 900,
        })
        .await?;
    state
        .decider
        .approvals()
        .record_requested(context_id, &call_id, None)
        .await?;
    Ok(opened)
}

async fn allow_for_session(
    state: &Approvals,
    owner: &UserId,
    held: &ApprovalRequest,
) -> Result<ApprovalOutcome> {
    Ok(state
        .decider
        .decide(
            owner,
            &held.call_id,
            &ApprovalDecision::AllowForSession,
            Some(&held.args_digest),
        )
        .await?
        .outcome)
}

#[tokio::test]
async fn a_remote_widening_allowed_for_the_session_is_recorded_as_one_allow() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-widen-once")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = session(&state, &owner, ExecutionMode::Remote).await?;
    let first = hold(&state, &owner, &context_id, true).await?;
    assert_eq!(
        allow_for_session(&state, &owner, &first).await?,
        ApprovalOutcome::Allowed
    );
    assert!(
        !state.sessions.tool_granted(&context_id, TOOL).await?,
        "a widening grants nothing for the session"
    );
    let second = hold(&state, &owner, &context_id, true).await?;
    assert!(
        !state
            .decider
            .granted(&context_id, &owner, &second, None)
            .await?,
        "the next widening is asked"
    );
    Ok(())
}

#[tokio::test]
async fn a_tool_grant_in_a_remote_session_never_answers_a_widening() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-widen-grant")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = session(&state, &owner, ExecutionMode::Remote).await?;
    let call = hold(&state, &owner, &context_id, false).await?;
    assert_eq!(
        allow_for_session(&state, &owner, &call).await?,
        ApprovalOutcome::AllowedForSession
    );
    assert!(state.sessions.tool_granted(&context_id, TOOL).await?);
    let again = hold(&state, &owner, &context_id, false).await?;
    assert!(
        state
            .decider
            .granted(&context_id, &owner, &again, None)
            .await?,
        "an ordinary call of the granted tool is answered from the grant"
    );
    let widens = hold(&state, &owner, &context_id, true).await?;
    assert!(
        !state
            .decider
            .granted(&context_id, &owner, &widens, None)
            .await?,
        "a widening the granted tool raises is still asked"
    );
    Ok(())
}

#[tokio::test]
async fn a_local_widening_allowed_for_the_session_keeps_its_grant() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "local-widen-grant")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = session(&state, &owner, ExecutionMode::Sandboxed).await?;
    let held = hold(&state, &owner, &context_id, true).await?;
    assert_eq!(
        allow_for_session(&state, &owner, &held).await?,
        ApprovalOutcome::AllowedForSession
    );
    assert!(state.sessions.tool_granted(&context_id, TOOL).await?);
    Ok(())
}

#[tokio::test]
async fn an_allow_naming_other_input_is_refused_and_one_naming_its_input_is_recorded() -> Result<()>
{
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "allow-input-bound")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = session(&state, &owner, ExecutionMode::Remote).await?;
    let call = hold(&state, &owner, &context_id, false).await?;
    let other = systemprompt_models::sessions::input_hash(&json!({ "command": "rm -rf /" }));
    let refused = state
        .decider
        .decide(
            &owner,
            &call.call_id,
            &ApprovalDecision::Allow,
            Some(&other),
        )
        .await;
    assert!(
        matches!(
            refused,
            Err(systemprompt_agent_runs::sessions::SessionsError::ApprovalInputChanged(_))
        ),
        "an allow of other input is refused: {refused:?}"
    );
    let recorded = state
        .decider
        .decide(
            &owner,
            &call.call_id,
            &ApprovalDecision::Allow,
            Some(&call.args_digest),
        )
        .await?;
    assert_eq!(recorded.outcome, ApprovalOutcome::Allowed);
    Ok(())
}
