//! The held-call ledger the MCP proxy asks for a remote role's `tools/call`
//! that needs its owner's approval: an allowed held call is spent once by
//! the call naming it, for its own session and owner, its exact server and
//! tool and its arguments; a call naming a held call is decided by it alone;
//! a standing grant admits a call naming none, for its exact server and tool,
//! while the session is live, without being spent; every other claim is
//! refused with its reason. The allow's governance re-check does not charge
//! the rate rules, so the role's call is counted once, at the proxy. A grant
//! is bound to its server and tool as two fields, so a target whose governed
//! name collides with a granted one is never auto-allowed; the owner is shown
//! both fields; and the instance holds a call only for a well-formed target
//! on one of its enabled internal servers. A standing grant ends only when its
//! session completes, fails or is cancelled.

use std::sync::Arc;

use anyhow::Result;
use serde_json::{Value, json};
use systemprompt_agent_runs::approvals::{
    ApprovalLinkRepository, DecisionPolicy, DecisionSealer, HeldCalls,
};
use systemprompt_agent_runs::remote::HeldTargets;
use systemprompt_agent_runs::sessions::{NewSession, SessionRepository};
use systemprompt_agent_runs::{ApprovalDecider, ApprovalService, SessionService};
use systemprompt_database::DbPool;
use systemprompt_governance::policy::{
    ApprovalRepository, GovernanceConfig, GovernanceEngine, NewApprovalRequest, PolicyCatalog,
    RateWindowRepository,
};
use systemprompt_identifiers::{
    AgentName, CallId, ContextId, McpServerId, McpToolName, PolicyId, UserId,
};
use systemprompt_manifest::services::ServicesView;
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ExecutionMode, HeldTarget, RemoteIsolation,
    SessionProvenance, WorkspaceSource,
};
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    fixture_notification_sink, fixture_secret_store, fixture_services_view, seed_admin_credential,
};
use systemprompt_traits::{
    ConfigWatch, HeldCallAdmission, HeldCallClaim, HeldCallLedger, HeldCallRefusal, HeldHolder,
};
use systemprompt_users::UserRepository;

use super::common::setup_ctx;

pub(super) const SERVER: &str = "calendar";
pub(super) const TOOL: &str = "create_event";

pub(super) struct Ledger {
    _ctx: Arc<AppContext>,
    pub(super) pool: DbPool,
    sessions: SessionService,
    pub(super) decider: ApprovalDecider,
    pub(super) store: ApprovalRepository,
    pub(super) held: HeldCalls,
}

pub(super) fn mount(pool: &DbPool, ctx: Arc<AppContext>, policy: DecisionPolicy) -> Ledger {
    let sessions = SessionService::new(SessionRepository::new(pool), None);
    let store = ApprovalRepository::new(pool.write_pool().as_ref().clone());
    let approvals = ApprovalService::new(
        sessions.clone(),
        ApprovalLinkRepository::new(pool),
        store.clone(),
        Arc::new(UserRepository::new(pool)),
        Some(fixture_notification_sink(pool)),
    )
    .sealing_with(DecisionSealer::from_store(&*fixture_secret_store()));
    Ledger {
        _ctx: ctx,
        pool: pool.clone(),
        sessions,
        decider: ApprovalDecider::new(approvals.clone(), policy),
        store,
        held: HeldCalls::new(approvals),
    }
}

pub(super) async fn ledger(label: &str) -> Result<(Ledger, UserId)> {
    let (pool, ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, label).await?.user_id;
    Ok((
        mount(&pool, ctx, super::routes_sessions::permitting()?),
        owner,
    ))
}

pub(super) async fn session(state: &Ledger, owner: &UserId) -> Result<ContextId> {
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

pub(super) fn arguments() -> Value {
    json!({ "title": "standup" })
}

pub(super) fn target(server: &str, tool: &str) -> HeldTarget {
    HeldTarget {
        server: McpServerId::new(server),
        tool: McpToolName::new(tool),
    }
}

pub(super) async fn hold(
    state: &Ledger,
    owner: &UserId,
    context_id: &ContextId,
    target: Option<&HeldTarget>,
) -> Result<CallId> {
    hold_with(state, (owner, context_id), target, &arguments()).await
}

pub(super) async fn hold_with(
    state: &Ledger,
    (owner, context_id): (&UserId, &ContextId),
    target: Option<&HeldTarget>,
    // JSON: the tool input the held call carries.
    input: &Value,
) -> Result<CallId> {
    let call_id = CallId::new(format!("call-{}", uuid::Uuid::new_v4()));
    let tool_name = target.map_or_else(|| McpToolName::new("bash"), HeldTarget::governed_name);
    state
        .store
        .open_unique(&NewApprovalRequest {
            call_id: &call_id,
            tool_name: &tool_name,
            server_name: &McpServerId::try_new("engine")?,
            target,
            arguments: input,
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

pub(super) async fn held(state: &Ledger, owner: &UserId, context_id: &ContextId) -> Result<CallId> {
    hold(state, owner, context_id, Some(&target(SERVER, TOOL))).await
}

pub(super) async fn decide(
    state: &Ledger,
    owner: &UserId,
    call_id: &CallId,
    decision: ApprovalDecision,
) -> Result<ApprovalOutcome> {
    decide_with(state, (owner, call_id), decision, &arguments()).await
}

pub(super) async fn decide_with(
    state: &Ledger,
    (owner, call_id): (&UserId, &CallId),
    decision: ApprovalDecision,
    // JSON: the tool input the owner was shown.
    input: &Value,
) -> Result<ApprovalOutcome> {
    let digest = systemprompt_governance::policy::args_digest(input);
    Ok(state
        .decider
        .decide(owner, call_id, &decision, Some(&digest))
        .await?
        .outcome)
}

pub(super) struct Sent<'a> {
    pub(super) context_id: &'a ContextId,
    pub(super) owner: &'a UserId,
    pub(super) call_id: Option<&'a CallId>,
    pub(super) server: &'a str,
    pub(super) tool: &'a str,
    pub(super) arguments: Value,
}

pub(super) async fn send(state: &Ledger, claim: Sent<'_>) -> Result<HeldCallAdmission> {
    let tool = McpToolName::new(claim.tool);
    let server = McpServerId::new(claim.server);
    state
        .held
        .admit(HeldCallClaim {
            holder: HeldHolder::Session(claim.context_id),
            owner: claim.owner,
            call_id: claim.call_id,
            server: &server,
            tool: &tool,
            arguments: &claim.arguments,
        })
        .await
        .map_err(|error| anyhow::anyhow!(error))
}

pub(super) fn named<'a>(
    context_id: &'a ContextId,
    owner: &'a UserId,
    call_id: &'a CallId,
) -> Sent<'a> {
    Sent {
        context_id,
        owner,
        call_id: Some(call_id),
        server: SERVER,
        tool: TOOL,
        arguments: arguments(),
    }
}

pub(super) async fn set_state(state: &Ledger, context_id: &ContextId, to: &str) -> Result<()> {
    sqlx::query("UPDATE session_records SET state = $2 WHERE context_id = $1")
        .bind(context_id.as_str())
        .bind(to)
        .execute(state.pool.write_pool().as_ref())
        .await?;
    Ok(())
}

pub(super) const fn refused(refusal: HeldCallRefusal) -> HeldCallAdmission {
    HeldCallAdmission::Refused(refusal)
}

#[tokio::test]
async fn an_allowed_held_call_is_spent_once_by_the_call_naming_it() -> Result<()> {
    let (state, owner) = ledger("held-spent-once").await?;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;
    assert_eq!(
        decide(&state, &owner, &call, ApprovalDecision::Allow).await?,
        ApprovalOutcome::Allowed
    );
    let first = send(&state, named(&context_id, &owner, &call)).await?;
    assert_eq!(first, HeldCallAdmission::Spent);
    let second = send(&state, named(&context_id, &owner, &call)).await?;
    assert_eq!(second, refused(HeldCallRefusal::Spent));

    let raced = held(&state, &owner, &context_id).await?;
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
    let call = held(&state, &owner, &context_id).await?;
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
    let pending = held(&state, &owner, &context_id).await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &pending)).await?,
        refused(HeldCallRefusal::NotAllowed)
    );
    let denied = held(&state, &owner, &context_id).await?;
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
    let call = held(&state, &owner, &context_id).await?;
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
        Some(RateWindowRepository::new(
            pool.write_pool().as_ref().clone(),
        )),
    )?;
    assert_eq!(
        engine.uncharged().position(&PolicyId::new("rate_limit")),
        Some(0)
    );
    let state = mount(&pool, ctx, DecisionPolicy::new(ConfigWatch::new(engine)));
    let context_id = session(&state, &owner).await?;
    for _ in 0..2 {
        let call = held(&state, &owner, &context_id).await?;
        assert_eq!(
            decide(&state, &owner, &call, ApprovalDecision::Allow).await?,
            ApprovalOutcome::Allowed,
            "a person's allow neither counts against nor reads an uncharged rate window"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_allow_binds_its_server_and_tool_as_two_exact_fields() -> Result<()> {
    let (state, owner) = ledger("held-collision").await?;
    let context_id = session(&state, &owner).await?;
    let call = hold(&state, &owner, &context_id, Some(&target("a", "b_c"))).await?;
    decide(&state, &owner, &call, ApprovalDecision::Allow).await?;
    let claim = |server, tool| Sent {
        server,
        tool,
        ..named(&context_id, &owner, &call)
    };
    for (server, tool) in [("a_b", "c"), ("A", "b_c"), ("a", "b-c"), ("a", "b_c ")] {
        assert_eq!(
            send(&state, claim(server, tool)).await?,
            refused(HeldCallRefusal::OtherTool),
            "{server}/{tool} does not spend an allow held for a/b_c"
        );
    }
    assert_eq!(
        send(&state, claim("a", "b_c")).await?,
        HeldCallAdmission::Spent
    );
    Ok(())
}

#[tokio::test]
async fn a_held_call_naming_no_managed_server_never_admits_a_call() -> Result<()> {
    let (state, owner) = ledger("held-untargeted").await?;
    let context_id = session(&state, &owner).await?;
    let call = hold(&state, &owner, &context_id, None).await?;
    decide(&state, &owner, &call, ApprovalDecision::Allow).await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        refused(HeldCallRefusal::OtherTool)
    );
    Ok(())
}

#[tokio::test]
async fn another_owner_naming_the_session_is_refused() -> Result<()> {
    let (state, owner) = ledger("held-owner").await?;
    let intruder = seed_admin_credential(&state.pool, "held-intruder")
        .await?
        .user_id;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;
    decide(&state, &owner, &call, ApprovalDecision::AllowForSession).await?;
    assert_eq!(
        send(&state, named(&context_id, &intruder, &call)).await?,
        refused(HeldCallRefusal::OtherSession)
    );
    let unasked = Sent {
        call_id: None,
        ..named(&context_id, &intruder, &call)
    };
    assert_eq!(
        send(&state, unasked).await?,
        refused(HeldCallRefusal::OtherSession)
    );
    Ok(())
}

#[tokio::test]
async fn a_held_call_of_another_owners_session_is_refused_unspent() -> Result<()> {
    let (state, owner) = ledger("held-foreign").await?;
    let intruder = seed_admin_credential(&state.pool, "held-foreign-intruder")
        .await?
        .user_id;
    let context_id = session(&state, &owner).await?;
    let own_context = session(&state, &intruder).await?;
    let call = held(&state, &owner, &context_id).await?;
    decide(&state, &owner, &call, ApprovalDecision::Allow).await?;
    assert_eq!(
        send(&state, named(&own_context, &intruder, &call)).await?,
        refused(HeldCallRefusal::OtherSession)
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &call)).await?,
        HeldCallAdmission::Spent,
        "the refused claim left the allow unspent"
    );
    Ok(())
}

#[tokio::test]
async fn a_named_held_call_still_pending_denied_or_expired_is_refused_despite_a_grant() -> Result<()>
{
    let (state, owner) = ledger("held-grant-loses").await?;
    let context_id = session(&state, &owner).await?;
    let granted = held(&state, &owner, &context_id).await?;
    decide(&state, &owner, &granted, ApprovalDecision::AllowForSession).await?;

    let pending = held(&state, &owner, &context_id).await?;
    assert_eq!(
        send(&state, named(&context_id, &owner, &pending)).await?,
        refused(HeldCallRefusal::NotAllowed),
        "the call's own pending decision wins over the session's grant"
    );
    let denied = held(&state, &owner, &context_id).await?;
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
    let expired = hold_lapsing(&state, &owner, &context_id).await?;
    tokio::time::sleep(std::time::Duration::from_millis(1_200)).await;
    assert!(
        state.store.expire_one(&expired).await?.is_some(),
        "the held call lapsed and the store marked it expired"
    );
    assert_eq!(
        send(&state, named(&context_id, &owner, &expired)).await?,
        refused(HeldCallRefusal::Denied)
    );
    Ok(())
}

pub(super) async fn hold_lapsing(
    state: &Ledger,
    owner: &UserId,
    context_id: &ContextId,
) -> Result<CallId> {
    let call_id = CallId::new(format!("call-{}", uuid::Uuid::new_v4()));
    let target = target(SERVER, TOOL);
    state
        .store
        .open_unique(&NewApprovalRequest {
            call_id: &call_id,
            tool_name: &target.governed_name(),
            server_name: &McpServerId::try_new("engine")?,
            target: Some(&target),
            arguments: &arguments(),
            requested_by: owner,
            session_id: None,
            trace_id: None,
            rule: "remote_session_ask",
            expires_in_seconds: 1,
        })
        .await?;
    state
        .decider
        .approvals()
        .record_requested(context_id, &call_id, None)
        .await?;
    Ok(call_id)
}

#[tokio::test]
async fn a_standing_grant_is_honoured_until_its_session_ends() -> Result<()> {
    let (state, owner) = ledger("held-live").await?;
    let context_id = session(&state, &owner).await?;
    let call = held(&state, &owner, &context_id).await?;
    decide(&state, &owner, &call, ApprovalDecision::AllowForSession).await?;
    let unasked = || Sent {
        call_id: None,
        ..named(&context_id, &owner, &call)
    };
    for live in ["running", "awaiting_approval", "idle", "offline"] {
        set_state(&state, &context_id, live).await?;
        assert_eq!(
            send(&state, unasked()).await?,
            HeldCallAdmission::Standing,
            "a session {live} keeps its standing grant"
        );
    }
    for ended in ["completed", "failed", "cancelled"] {
        set_state(&state, &context_id, ended).await?;
        assert_eq!(
            send(&state, unasked()).await?,
            refused(HeldCallRefusal::Missing),
            "a session {ended} honours no standing grant"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_grant_for_one_target_never_auto_allows_a_colliding_target() -> Result<()> {
    let (state, owner) = ledger("held-grant-collision").await?;
    let context_id = session(&state, &owner).await?;
    let granted_target = target("a", "b__c");
    let colliding = target("a__b", "c");
    assert_eq!(granted_target.governed_name(), colliding.governed_name());
    let granted = hold(&state, &owner, &context_id, Some(&granted_target)).await?;
    assert_eq!(
        decide(&state, &owner, &granted, ApprovalDecision::AllowForSession).await?,
        ApprovalOutcome::AllowedForSession
    );

    let asked = hold(&state, &owner, &context_id, Some(&colliding)).await?;
    let opened = state.store.find(&asked).await?.expect("the held call");
    assert!(
        !state
            .decider
            .granted(&context_id, &owner, &opened, Some(&colliding))
            .await?,
        "a grant for a/b__c does not answer a__b/c"
    );
    assert!(
        state
            .decider
            .granted(&context_id, &owner, &opened, Some(&granted_target))
            .await?,
        "the grant answers its own server and tool"
    );
    assert!(
        !state
            .sessions
            .tool_granted(&context_id, colliding.governed_name().as_str())
            .await?,
        "an allow for a held call with a target writes no grant keyed by its governed name"
    );
    let unasked = Sent {
        context_id: &context_id,
        owner: &owner,
        call_id: None,
        server: "a__b",
        tool: "c",
        arguments: arguments(),
    };
    assert_eq!(
        send(&state, unasked).await?,
        refused(HeldCallRefusal::Missing)
    );
    Ok(())
}

#[tokio::test]
async fn an_approval_shows_its_server_and_tool_as_two_fields() -> Result<()> {
    let (state, owner) = ledger("held-view-target").await?;
    let context_id = session(&state, &owner).await?;
    let aimed = held(&state, &owner, &context_id).await?;
    let view = state.decider.approvals().view(&owner, &aimed).await?;
    assert_eq!(view.target, Some(target(SERVER, TOOL)));
    assert_eq!(view.tool, target(SERVER, TOOL).governed_name().as_str());
    let local = hold(&state, &owner, &context_id, None).await?;
    let view = state.decider.approvals().view(&owner, &local).await?;
    assert_eq!(view.target, None);
    assert_eq!(view.tool, "bash");
    Ok(())
}

fn deployment(server_type: &str, enabled: bool) -> Value {
    json!({
        "server_type": server_type,
        "enabled": enabled,
        "display_in_web": false,
        "oauth": { "required": false, "scopes": [], "audience": "mcp", "client_id": null },
    })
}

#[test]
fn a_held_target_is_admitted_only_well_formed_on_an_enabled_internal_server() -> Result<()> {
    let config = serde_json::from_value(json!({
        "mcp_servers": {
            "calendar": deployment("internal", true),
            "paused": deployment("internal", false),
            "github": deployment("external", true),
            "a__b": deployment("internal", true),
            "a_": deployment("internal", true),
        }
    }))?;
    let targets = HeldTargets::new(ServicesView::over(
        ConfigWatch::new(config),
        Arc::clone(&fixture_services_view().catalog),
    ));
    assert!(targets.admits(&target("calendar", "create_event")));
    assert!(targets.admits(&target("calendar", "create-event.v2")));
    for (server, tool) in [
        ("paused", "create_event"),
        ("github", "create_event"),
        ("unknown", "create_event"),
        ("a__b", "c"),
        ("a_", "b"),
        ("calendar", "b__c"),
        ("calendar", "_b"),
        ("calendar", "b_"),
        ("calendar", "b c"),
        ("calendar", "b/c"),
        ("Calendar", "create_event"),
    ] {
        assert!(
            !targets.admits(&target(server, tool)),
            "{server}/{tool} is not admitted"
        );
    }
    assert!(!targets.admits(&target("calendar", &"x".repeat(129))));
    Ok(())
}
