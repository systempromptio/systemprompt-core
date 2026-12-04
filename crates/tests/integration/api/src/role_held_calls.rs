//! The held-call ledger the MCP proxy asks for a remote role's `tools/call`
//! that needs its owner's approval: an allowed held call is spent once by
//! the call naming it, for its own session and owner, tool and arguments; a
//! standing grant admits its tool for the session without being spent; every
//! other claim is refused with its reason. The allow's governance re-check
//! does not charge the rate rules, so the role's call is counted once, at the
//! proxy.

use std::sync::Arc;

use anyhow::Result;
use serde_json::{Value, json};
use systemprompt_agent_runs::approvals::{
    ApprovalLinkRepository, DecisionPolicy, HeldCalls, engine_tool_name,
};
use systemprompt_agent_runs::sessions::{NewSession, SessionRepository};
use systemprompt_agent_runs::{ApprovalDecider, ApprovalService, SessionService};
use systemprompt_database::DbPool;
use systemprompt_governance::policy::{
    ApprovalRepository, GovernanceConfig, GovernanceEngine, NewApprovalRequest, PolicyCatalog,
};
use systemprompt_identifiers::{
    AgentName, CallId, ContextId, McpServerId, McpToolName, PolicyId, ServiceName, UserId,
};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ExecutionMode, RemoteIsolation, SessionProvenance,
    WorkspaceSource,
};
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{fixture_notification_sink, seed_admin_credential};
use systemprompt_traits::{
    ConfigWatch, HeldCallAdmission, HeldCallClaim, HeldCallLedger, HeldCallRefusal,
};
use systemprompt_users::UserRepository;

use super::common::setup_ctx;

const SERVER: &str = "calendar";
const TOOL: &str = "create_event";

struct Ledger {
    _ctx: Arc<AppContext>,
    sessions: SessionService,
    decider: ApprovalDecider,
    store: ApprovalRepository,
    held: HeldCalls,
}

fn mount(pool: &DbPool, ctx: Arc<AppContext>, policy: DecisionPolicy) -> Ledger {
    let sessions = SessionService::new(SessionRepository::new(pool), None);
    let store = ApprovalRepository::new(pool.write_pool().as_ref().clone());
    let approvals = ApprovalService::new(
        sessions.clone(),
        ApprovalLinkRepository::new(pool),
        store.clone(),
        Arc::new(UserRepository::new(pool)),
        Some(fixture_notification_sink(pool)),
    );
    Ledger {
        _ctx: ctx,
        sessions,
        decider: ApprovalDecider::new(approvals.clone(), policy),
        store,
        held: HeldCalls::new(approvals),
    }
}

async fn ledger(label: &str) -> Result<(Ledger, UserId)> {
    let (pool, ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, label).await?.user_id;
    Ok((
        mount(&pool, ctx, super::routes_sessions::permitting()?),
        owner,
    ))
}

async fn session(state: &Ledger, owner: &UserId) -> Result<ContextId> {
    let context_id = ContextId::generate();
    state
        .sessions
        .create(NewSession {
            context_id: &context_id,
            owner,
            agent: &AgentName::try_new("test-agent")?,
            mode: ExecutionMode::Remote,
            provenance: &SessionProvenance::Instance,
            isolation: Some(RemoteIsolation::Sandbox),
            workspace: &WorkspaceSource::None,
        })
        .await?;
    Ok(context_id)
}

fn arguments() -> Value {
    json!({ "title": "standup" })
}

async fn hold(
    state: &Ledger,
    owner: &UserId,
    context_id: &ContextId,
    tool: &str,
) -> Result<CallId> {
    let call_id = CallId::new(format!("call-{}", uuid::Uuid::new_v4()));
    let engine_tool = engine_tool_name(&ServiceName::new(SERVER), &McpToolName::new(tool));
    state
        .store
        .open_unique(&NewApprovalRequest {
            call_id: &call_id,
            tool_name: &engine_tool,
            server_name: &McpServerId::try_new("engine")?,
            arguments: &arguments(),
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
    Ok(call_id)
}

async fn decide(
    state: &Ledger,
    owner: &UserId,
    call_id: &CallId,
    decision: ApprovalDecision,
) -> Result<ApprovalOutcome> {
    let digest = systemprompt_governance::policy::args_digest(&arguments());
    Ok(state
        .decider
        .decide(owner, call_id, &decision, Some(&digest))
        .await?
        .outcome)
}

struct Sent<'a> {
    context_id: &'a ContextId,
    owner: &'a UserId,
    call_id: Option<&'a CallId>,
    tool: &'a str,
    arguments: Value,
}

async fn send(state: &Ledger, claim: Sent<'_>) -> Result<HeldCallAdmission> {
    let tool = McpToolName::new(claim.tool);
    let server = ServiceName::new(SERVER);
    state
        .held
        .admit(HeldCallClaim {
            context_id: claim.context_id,
            owner: claim.owner,
            call_id: claim.call_id,
            server: &server,
            tool: &tool,
            arguments: &claim.arguments,
        })
        .await
        .map_err(|error| anyhow::anyhow!(error))
}

fn named<'a>(context_id: &'a ContextId, owner: &'a UserId, call_id: &'a CallId) -> Sent<'a> {
    Sent {
        context_id,
        owner,
        call_id: Some(call_id),
        tool: TOOL,
        arguments: arguments(),
    }
}

const fn refused(refusal: HeldCallRefusal) -> HeldCallAdmission {
    HeldCallAdmission::Refused(refusal)
}

#[tokio::test]
async fn an_allowed_held_call_is_spent_once_by_the_call_naming_it() -> Result<()> {
    let (state, owner) = ledger("held-spent-once").await?;
    let context_id = session(&state, &owner).await?;
    let call = hold(&state, &owner, &context_id, TOOL).await?;
    assert_eq!(
        decide(&state, &owner, &call, ApprovalDecision::Allow).await?,
        ApprovalOutcome::Allowed
    );
    let first = send(&state, named(&context_id, &owner, &call)).await?;
    assert_eq!(first, HeldCallAdmission::Spent);
    let second = send(&state, named(&context_id, &owner, &call)).await?;
    assert_eq!(second, refused(HeldCallRefusal::Spent));

    let raced = hold(&state, &owner, &context_id, TOOL).await?;
    decide(&state, &owner, &raced, ApprovalDecision::Allow).await?;
    let (a, b) = tokio::join!(
        send(&state, named(&context_id, &owner, &raced)),
        send(&state, named(&context_id, &owner, &raced)),
    );
    let spent = [a?, b?]
        .iter()
        .filter(|admission| **admission == HeldCallAdmission::Spent)
        .count();
    assert_eq!(spent, 1, "two concurrent sends of one allow spend it once");
    Ok(())
}

#[tokio::test]
async fn a_call_that_does_not_match_its_held_call_is_refused_with_its_reason() -> Result<()> {
    let (state, owner) = ledger("held-mismatch").await?;
    let context_id = session(&state, &owner).await?;
    let other_session = session(&state, &owner).await?;
    let call = hold(&state, &owner, &context_id, TOOL).await?;
    decide(&state, &owner, &call, ApprovalDecision::Allow).await?;

    let missing = Sent {
        call_id: None,
        ..named(&context_id, &owner, &call)
    };
    assert_eq!(
        send(&state, missing).await?,
        refused(HeldCallRefusal::Missing)
    );
    let unknown = CallId::new("call-nobody-held");
    assert_eq!(
        send(&state, named(&context_id, &owner, &unknown)).await?,
        refused(HeldCallRefusal::Unknown)
    );
    assert_eq!(
        send(&state, named(&other_session, &owner, &call)).await?,
        refused(HeldCallRefusal::OtherSession),
        "another session of the same owner cannot spend this session's allow"
    );
    let other_tool = Sent {
        tool: "delete_event",
        ..named(&context_id, &owner, &call)
    };
    assert_eq!(
        send(&state, other_tool).await?,
        refused(HeldCallRefusal::OtherTool)
    );
    let other_arguments = Sent {
        arguments: json!({ "title": "all-hands" }),
        ..named(&context_id, &owner, &call)
    };
    assert_eq!(
        send(&state, other_arguments).await?,
        refused(HeldCallRefusal::OtherArguments)
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        HeldCallAdmission::Spent,
        "none of the refused sends spent the allow"
    );
    Ok(())
}

#[tokio::test]
async fn a_held_call_not_yet_allowed_or_denied_is_refused() -> Result<()> {
    let (state, owner) = ledger("held-undecided").await?;
    let context_id = session(&state, &owner).await?;
    let pending = hold(&state, &owner, &context_id, TOOL).await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &pending)).await?,
        refused(HeldCallRefusal::NotAllowed)
    );
    let denied = hold(&state, &owner, &context_id, TOOL).await?;
    decide(
        &state,
        &owner,
        &denied,
        ApprovalDecision::Deny { feedback: None },
    )
    .await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &denied)).await?,
        refused(HeldCallRefusal::Denied)
    );
    Ok(())
}

#[tokio::test]
async fn a_standing_grant_admits_its_tool_for_the_session_without_being_spent() -> Result<()> {
    let (state, owner) = ledger("held-standing").await?;
    let context_id = session(&state, &owner).await?;
    let call = hold(&state, &owner, &context_id, TOOL).await?;
    assert_eq!(
        decide(&state, &owner, &call, ApprovalDecision::AllowForSession).await?,
        ApprovalOutcome::AllowedForSession
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        HeldCallAdmission::Spent
    );
    for _ in 0..2 {
        let unasked = Sent {
            call_id: None,
            arguments: json!({ "title": "retro" }),
            ..named(&context_id, &owner, &call)
        };
        assert_eq!(send(&state, unasked).await?, HeldCallAdmission::Standing);
    }
    let other_tool = Sent {
        call_id: None,
        tool: "delete_event",
        ..named(&context_id, &owner, &call)
    };
    assert_eq!(
        send(&state, other_tool).await?,
        refused(HeldCallRefusal::Missing)
    );
    let elsewhere = session(&state, &owner).await?;
    let unasked = Sent {
        call_id: None,
        ..named(&elsewhere, &owner, &call)
    };
    assert_eq!(
        send(&state, unasked).await?,
        refused(HeldCallRefusal::Missing),
        "the grant stands for its own session only"
    );
    Ok(())
}

#[tokio::test]
async fn the_allow_recheck_is_not_charged_as_another_call() -> Result<()> {
    let (pool, ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "held-rate-once")
        .await?
        .user_id;
    let engine = GovernanceEngine::from_config(
        &GovernanceConfig::parse(
            "governance:\n  policies:\n    - id: rate_limit\n      requests_per_window: 1\n      window_secs: 60\n",
        )?,
        &PolicyCatalog::builtin(),
        None,
    )?;
    assert_eq!(
        engine.uncharged().position(&PolicyId::new("rate_limit")),
        Some(0)
    );
    let state = mount(&pool, ctx, DecisionPolicy::new(ConfigWatch::new(engine)));
    let context_id = session(&state, &owner).await?;
    for _ in 0..2 {
        let call = hold(&state, &owner, &context_id, TOOL).await?;
        assert_eq!(
            decide(&state, &owner, &call, ApprovalDecision::Allow).await?,
            ApprovalOutcome::Allowed,
            "a person's allow neither counts against nor reads an uncharged rate window"
        );
    }
    Ok(())
}
