//! `/api/v1/sessions` and `/api/v1/approvals`: the caller's sessions only,
//! a stream that resumes with no gap and no duplicate and never carries raw
//! tool arguments, and held calls decided once, by their owner, with a
//! timeout that denies.

use std::sync::Arc;

use anyhow::Result;
use axum::{Extension, Router};
use chrono::Utc;
use http::StatusCode;
use serde_json::{Value, json};
use systemprompt_agent_runs::approvals::{ApprovalLinkRepository, DecisionPolicy};
use systemprompt_agent_runs::schedules::{ScheduleAgents, ScheduleRepository, ScheduleService};
use systemprompt_agent_runs::sessions::{NewSession, SessionRepository};
use systemprompt_agent_runs::{ApprovalDecider, ApprovalService, SessionService};
use systemprompt_agent_runs_entry::http::sessions::{approval_routes, session_routes};
use systemprompt_database::DbPool;
use systemprompt_governance::policy::{
    ApprovalRepository, GovernanceConfig, GovernanceEngine, NewApprovalRequest, PolicyCatalog,
};
use systemprompt_identifiers::{
    AgentName, AiToolCallId, CallId, ContextId, DeviceId, McpServerId, McpToolName, MessageId,
    ScheduledJobId, UserId,
};
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, MessageRole, TextMessageContentPayload,
    TextMessageEndPayload, TextMessageStartPayload, ToolCallArgsPayload, ToolCallEndPayload,
    ToolCallStartPayload,
};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, CreateScheduleRequest, ExecutionMode, RemoteIsolation,
    ScheduleCadence, SessionCursor, SessionEvent, SessionProvenance, SessionState, TurnIndex,
    WorkspaceSource,
};
use systemprompt_runtime::Kernel;
use systemprompt_test_fixtures::{
    fixture_kernel, fixture_notification_sink, seed_admin_credential,
};
use systemprompt_traits::{ConfigWatch, Dependencies};
use systemprompt_users::UserRepository;
use tower::ServiceExt;

use super::common::{body_to_string, empty_get, json_post, request_context, setup_ctx};

const SECRET: &str = "sk-live-0123456789";

pub(crate) struct Sessions {
    sessions_router: Router,
    approvals_router: Router,
    pub(crate) sessions: SessionService,
    approvals: ApprovalService,
    schedules: ScheduleService,
    store: ApprovalRepository,
    _kernel: Arc<Kernel>,
}

impl Sessions {
    pub(crate) fn sessions_as(&self, user: &UserId) -> Router {
        self.sessions_router
            .clone()
            .layer(Extension(request_context(user.as_str())))
    }

    pub(crate) fn approvals_as(&self, user: &UserId) -> Router {
        self.approvals_router
            .clone()
            .layer(Extension(request_context(user.as_str())))
    }
}

pub(crate) fn permitting_watch() -> Result<ConfigWatch<GovernanceEngine>> {
    let engine = GovernanceEngine::from_config(
        &GovernanceConfig::parse("governance:\n  policies: []\n")?,
        &PolicyCatalog::builtin(),
        None,
    )?;
    Ok(ConfigWatch::new(engine))
}

pub(crate) fn permitting() -> Result<DecisionPolicy> {
    Ok(DecisionPolicy::new(permitting_watch()?))
}

pub(crate) fn mount(pool: &DbPool) -> Result<Sessions> {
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
    let decider = ApprovalDecider::new(approvals.clone(), permitting()?);
    let schedules = ScheduleService::new(
        ScheduleRepository::new(pool),
        None,
        ScheduleAgents::new(
            Arc::new(crate::session_schedule_agents::FixtureAgents),
            Arc::new(UserRepository::new(pool)),
        ),
    );
    let seed = Dependencies::default()
        .with(Arc::clone(pool))
        .with(sessions.clone())
        .with(approvals.clone())
        .with(decider)
        .with(schedules.clone());
    let kernel = Arc::new(fixture_kernel(pool, seed));
    let merge = |set: systemprompt_extension::router::RouteSet| -> Result<Router> {
        Ok(set
            .materialize(&kernel.resolved())?
            .into_iter()
            .fold(Router::new(), Router::merge))
    };
    Ok(Sessions {
        sessions_router: merge(session_routes())?,
        approvals_router: merge(approval_routes())?,
        sessions,
        approvals,
        schedules,
        store,
        _kernel: kernel,
    })
}

pub(crate) async fn remote_session(state: &Sessions, owner: &UserId) -> Result<ContextId> {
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
            node_id: None,
            model: None,
            effort: None,
        })
        .await?;
    Ok(context_id)
}

pub(crate) async fn nightly_schedule(state: &Sessions, owner: &UserId) -> Result<ScheduledJobId> {
    let created = state
        .schedules
        .create(
            owner,
            &CreateScheduleRequest {
                name: "Nightly triage".to_owned(),
                agent: AgentName::try_new("test-agent")?,
                prompt: "Triage the inbox".to_owned(),
                workspace: WorkspaceSource::None,
                cadence: Some(ScheduleCadence {
                    cron: "0 2 * * *".to_owned(),
                    time_zone: None,
                }),
                model: None,
            },
        )
        .await?;
    Ok(created.id)
}

async fn device_session(state: &Sessions, owner: &UserId) -> Result<ContextId> {
    let context_id = ContextId::generate();
    state
        .sessions
        .create(NewSession {
            context_id: &context_id,
            owner,
            agent: &AgentName::try_new("test-agent")?,
            mode: ExecutionMode::Sandboxed,
            provenance: &SessionProvenance::Device {
                device_id: DeviceId::try_new(format!("dev-{context_id}"))?,
            },
            isolation: None,
            workspace: &WorkspaceSource::None,
            node_id: None,
            model: None,
            effort: None,
        })
        .await?;
    Ok(context_id)
}

pub(crate) fn text_events(id: &str, deltas: &[&str]) -> Vec<AgUiEvent> {
    let message_id = MessageId::new(id);
    let mut events = vec![AgUiEvent::TextMessageStart {
        timestamp: Utc::now(),
        payload: TextMessageStartPayload {
            message_id: message_id.clone(),
            role: MessageRole::Assistant,
        },
    }];
    events.extend(deltas.iter().map(|delta| AgUiEvent::TextMessageContent {
        timestamp: Utc::now(),
        payload: TextMessageContentPayload {
            message_id: message_id.clone(),
            delta: (*delta).to_owned(),
        },
    }));
    events.push(AgUiEvent::TextMessageEnd {
        timestamp: Utc::now(),
        payload: TextMessageEndPayload { message_id },
    });
    events
}

fn tool_call_events(id: &str, arguments: &str) -> Vec<AgUiEvent> {
    let tool_call_id = AiToolCallId::new(id);
    let (head, tail) = arguments.split_at(arguments.len() / 2);
    let mut events = vec![AgUiEvent::ToolCallStart {
        timestamp: Utc::now(),
        payload: ToolCallStartPayload {
            tool_call_id: tool_call_id.clone(),
            tool_call_name: "fetch_page".to_owned(),
            parent_message_id: None,
        },
    }];
    for delta in [head, tail] {
        events.push(AgUiEvent::ToolCallArgs {
            timestamp: Utc::now(),
            payload: ToolCallArgsPayload {
                tool_call_id: tool_call_id.clone(),
                delta: delta.to_owned(),
            },
        });
    }
    events.push(AgUiEvent::ToolCallEnd {
        timestamp: Utc::now(),
        payload: ToolCallEndPayload { tool_call_id },
    });
    events
}

async fn send(app: Router, req: http::Request<axum::body::Body>) -> Result<(StatusCode, Value)> {
    let resp = app.oneshot(req).await?;
    let (status, body) = body_to_string(resp).await?;
    Ok((status, serde_json::from_str(&body).unwrap_or(Value::Null)))
}

pub(crate) async fn stream_text(
    app: Router,
    uri: &str,
    last_event_id: Option<&str>,
) -> Result<String> {
    let mut req = http::Request::builder().uri(uri);
    if let Some(id) = last_event_id {
        req = req.header("last-event-id", id);
    }
    let resp = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        body_to_string(app.oneshot(req.body(axum::body::Body::empty())?).await?),
    )
    .await??;
    assert_eq!(resp.0, StatusCode::OK, "{}", resp.1);
    Ok(resp.1)
}

pub(crate) fn event_ids(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(|line| {
            line.strip_prefix("id: ")
                .or_else(|| line.strip_prefix("id:"))
        })
        .filter_map(|id| id.trim().parse().ok())
        .collect()
}

pub(crate) async fn hold_call(
    state: &Sessions,
    owner: &UserId,
    context_id: &ContextId,
    expires_in_seconds: u64,
) -> Result<CallId> {
    let call_id = CallId::new(format!("call-{}", uuid::Uuid::new_v4()));
    state
        .store
        .open(&NewApprovalRequest {
            call_id: &call_id,
            tool_name: &McpToolName::try_new("fetch_page")?,
            server_name: &McpServerId::try_new("web")?,
            target: None,
            arguments: &json!({ "url": "https://example.test/a", "api_key": SECRET }),
            requested_by: owner,
            session_id: None,
            trace_id: None,
            rule: "require_approval",
            expires_in_seconds,
        })
        .await?;
    state
        .approvals
        .record_requested(context_id, &call_id, None)
        .await?;
    Ok(call_id)
}

fn decision(body: Value) -> Value {
    json!({ "decision": body })
}

/// An allow of `kind` naming the hash of the input the held call holds, as a
/// client that was shown the call sends it.
async fn bound(state: &Sessions, call_id: &CallId, kind: &str) -> Result<Value> {
    let held = state
        .store
        .find(call_id)
        .await?
        .expect("the held call is recorded");
    Ok(json!({ "decision": { "kind": kind }, "input_hash": held.args_digest }))
}

#[tokio::test]
async fn the_list_shows_only_the_callers_sessions() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-list-owner")
        .await?
        .user_id;
    let other = seed_admin_credential(&pool, "sessions-list-other")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let mine = remote_session(&state, &owner).await?;
    let local = device_session(&state, &owner).await?;
    let theirs = remote_session(&state, &other).await?;

    let (status, page) = send(state.sessions_as(&owner), empty_get("/")).await?;
    assert_eq!(status, StatusCode::OK, "{page}");
    let listed: Vec<&str> = page["sessions"]
        .as_array()
        .expect("sessions")
        .iter()
        .filter_map(|s| s["context_id"].as_str())
        .collect();
    assert!(listed.contains(&mine.as_str()) && listed.contains(&local.as_str()));
    assert!(
        !listed.contains(&theirs.as_str()),
        "another user's session is never listed"
    );

    let (status, page) = send(state.sessions_as(&owner), empty_get("/?modes=remote")).await?;
    assert_eq!(status, StatusCode::OK);
    let remote: Vec<&str> = page["sessions"]
        .as_array()
        .expect("sessions")
        .iter()
        .filter_map(|s| s["context_id"].as_str())
        .collect();
    assert!(remote.contains(&mine.as_str()) && !remote.contains(&local.as_str()));

    let (status, _) = send(state.sessions_as(&owner), empty_get("/?colour=red")).await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = send(state.sessions_as(&owner), empty_get(&format!("/{theirs}"))).await?;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another user's session reads as absent"
    );
    let (status, _) = send(
        state.sessions_as(&owner),
        json_post(
            &format!("/{theirs}/control"),
            json!({ "command": { "kind": "cancel" } }),
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    Ok(())
}

#[tokio::test]
async fn the_stream_resumes_with_no_gap_and_no_duplicate() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-stream")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let recorded = state
        .sessions
        .append_next(
            &context_id,
            TurnIndex(0),
            text_events("m-1", &["alpha ", "beta"]),
        )
        .await?;
    assert_eq!(recorded.len(), 4);
    state
        .sessions
        .update_state(&context_id, SessionState::Completed)
        .await?;

    let uri = format!("/{context_id}/stream");
    let resumed = stream_text(state.sessions_as(&owner), &uri, Some("1")).await?;
    assert_eq!(event_ids(&resumed), vec![2, 3, 4], "{resumed}");
    assert!(resumed.contains("event: end"));

    let fresh = stream_text(state.sessions_as(&owner), &uri, None).await?;
    let ids = event_ids(&fresh);
    assert_eq!(
        ids.first(),
        Some(&4),
        "the snapshot carries the cursor it covers"
    );
    assert!(fresh.contains("MESSAGES_SNAPSHOT") && fresh.contains("alpha beta"));
    assert_eq!(ids.iter().filter(|id| **id == 4).count(), 1, "{fresh}");

    let local = device_session(&state, &owner).await?;
    let published: Vec<SessionEvent> = text_events("m-2", &["one"])
        .into_iter()
        .zip(0u64..)
        .map(|(event, seq)| SessionEvent {
            seq: SessionCursor(seq),
            turn: TurnIndex(0),
            event,
        })
        .collect();
    assert_eq!(state.sessions.append(&local, &published).await?.len(), 3);
    assert!(
        state.sessions.append(&local, &published).await?.is_empty(),
        "an upload resent after a disconnect records nothing twice"
    );
    let mut changed = published[1].clone();
    changed.event = text_events("m-2", &["two"]).remove(1);
    assert!(state.sessions.append(&local, &[changed]).await.is_err());
    Ok(())
}

#[tokio::test]
async fn a_released_session_streams_its_whole_log_then_ends_and_only_for_its_owner() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-stream-released")
        .await?
        .user_id;
    let other = seed_admin_credential(&pool, "sessions-stream-released-other")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let recorded = state
        .sessions
        .append_next(
            &context_id,
            TurnIndex(0),
            text_events("m-1", &["alpha ", "beta"]),
        )
        .await?;
    assert_eq!(recorded.len(), 4);
    state
        .sessions
        .update_state(&context_id, SessionState::Released)
        .await?;

    let uri = format!("/{context_id}/stream");
    let streamed = stream_text(state.sessions_as(&owner), &uri, Some("0")).await?;
    assert_eq!(event_ids(&streamed), vec![1, 2, 3, 4], "{streamed}");
    assert!(streamed.contains("event: end"), "{streamed}");

    let running = remote_session(&state, &owner).await?;
    for (target, resume) in [
        (&context_id, Some("0")),
        (&context_id, None),
        (&running, None),
    ] {
        let mut req = http::Request::builder().uri(format!("/{target}/stream"));
        if let Some(id) = resume {
            req = req.header("last-event-id", id);
        }
        let resp = state
            .sessions_as(&other)
            .oneshot(req.body(axum::body::Body::empty())?)
            .await?;
        assert_eq!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "a non-owner's stream of {target} reads as absent"
        );
    }
    Ok(())
}

#[tokio::test]
async fn raw_tool_arguments_never_reach_the_client() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-redaction")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let arguments = json!({ "url": "https://example.test/", "api_key": SECRET }).to_string();
    state
        .sessions
        .append_next(
            &context_id,
            TurnIndex(0),
            tool_call_events("tc-1", &arguments),
        )
        .await?;

    let (status, detail) = send(
        state.sessions_as(&owner),
        empty_get(&format!("/{context_id}")),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let detail = detail.to_string();
    assert!(!detail.contains(SECRET), "{detail}");
    assert!(detail.contains("fetch_page") && detail.contains("[REDACTED]"));

    state
        .sessions
        .update_state(&context_id, SessionState::Completed)
        .await?;
    let uri = format!("/{context_id}/stream");
    for last in [None, Some("0")] {
        let text = stream_text(state.sessions_as(&owner), &uri, last).await?;
        assert!(!text.contains(SECRET), "{text}");
        assert!(
            !text.contains("sk-live"),
            "a fragment of the arguments is withheld"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_approval_is_decided_once_and_only_by_its_owner() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "approvals-owner")
        .await?
        .user_id;
    let other = seed_admin_credential(&pool, "approvals-other")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let call_id = hold_call(&state, &owner, &context_id, 900).await?;

    let (status, pending) = send(state.approvals_as(&owner), empty_get("/")).await?;
    assert_eq!(status, StatusCode::OK, "{pending}");
    let approvals = pending["approvals"].as_array().expect("approvals");
    let view = approvals
        .iter()
        .find(|a| a["call_id"] == call_id.as_str())
        .expect("the held call is listed");
    assert_eq!(view["context_id"], context_id.as_str());
    assert!(
        !view.to_string().contains(SECRET),
        "only the redacted summary is shown"
    );

    let (status, others) = send(state.approvals_as(&other), empty_get("/")).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(!others.to_string().contains(call_id.as_str()));
    let (status, _) = send(
        state.approvals_as(&other),
        empty_get(&format!("/{call_id}")),
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another user's held call does not exist to the caller"
    );
    let (status, _) = send(
        state.approvals_as(&other),
        json_post(
            &format!("/{call_id}/decision"),
            decision(json!({ "kind": "allow" })),
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "a non-owner cannot decide");

    let (status, first) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{call_id}/decision"),
            bound(&state, &call_id, "allow").await?,
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["recording"], "recorded");
    assert_eq!(first["outcome"]["kind"], "allowed");
    assert_eq!(first["decided_by"], owner.as_str());

    let (status, second) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{call_id}/decision"),
            decision(json!({ "kind": "deny", "feedback": "changed my mind" })),
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(second["recording"], "already_decided");
    assert_eq!(
        second["outcome"]["kind"], "allowed",
        "the first decision stands"
    );

    let log = state
        .sessions
        .client_events_after(&context_id, None, 100)
        .await?;
    let log = serde_json::to_string(&log)?;
    assert_eq!(log.matches("approval_decided").count(), 1, "{log}");
    Ok(())
}

#[tokio::test]
async fn with_no_governance_watch_there_is_no_decider_and_no_approval_routes() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let state = mount(&pool)?;
    let seed = Dependencies::default()
        .with(Arc::clone(&pool))
        .with(state.sessions.clone())
        .with(state.approvals.clone())
        .with(state.schedules.clone());
    let kernel = fixture_kernel(&pool, seed);
    assert!(ApprovalDecider::provide(&kernel.resolved()).is_err());
    assert!(approval_routes().materialize(&kernel.resolved()).is_err());
    Ok(())
}

#[tokio::test]
async fn a_decider_provided_from_the_seeded_governance_watch_allows_a_held_call() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "approvals-seeded-policy")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let seed = Dependencies::default()
        .with(Arc::clone(&pool))
        .with(state.approvals.clone())
        .with(permitting_watch()?);
    let kernel = fixture_kernel(&pool, seed);
    let decider = ApprovalDecider::provide(&kernel.resolved())?;
    let context_id = remote_session(&state, &owner).await?;
    let call_id = hold_call(&state, &owner, &context_id, 900).await?;
    let held = state
        .store
        .find(&call_id)
        .await?
        .expect("the held call is recorded");
    let allowed = decider
        .decide(
            &owner,
            &call_id,
            &ApprovalDecision::Allow,
            Some(&held.args_digest),
        )
        .await?;
    assert_eq!(allowed.outcome, ApprovalOutcome::Allowed);
    Ok(())
}

#[tokio::test]
async fn an_allow_that_names_no_input_hash_is_recorded_and_a_deny_needs_none() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "approvals-unbound")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let allowed_call = hold_call(&state, &owner, &context_id, 900).await?;
    let (status, allowed) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{allowed_call}/decision"),
            decision(json!({ "kind": "allow" })),
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{allowed}");
    assert_eq!(allowed["outcome"]["kind"], "allowed");
    let denied_call = hold_call(&state, &owner, &context_id, 900).await?;
    let (status, denied) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{denied_call}/decision"),
            decision(json!({ "kind": "deny" })),
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{denied}");
    assert_eq!(denied["outcome"]["kind"], "denied");
    Ok(())
}

#[tokio::test]
async fn a_denial_carries_its_feedback() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "approvals-deny")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let call_id = hold_call(&state, &owner, &context_id, 900).await?;
    let (status, denied) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{call_id}/decision"),
            decision(json!({ "kind": "deny", "feedback": "use the staging host" })),
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{denied}");
    assert_eq!(denied["recording"], "recorded");
    assert_eq!(denied["outcome"]["kind"], "denied");
    assert_eq!(denied["outcome"]["feedback"], "use the staging host");
    Ok(())
}

#[tokio::test]
async fn an_unanswered_approval_times_out_and_denies() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "approvals-timeout")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let decided_late = hold_call(&state, &owner, &context_id, 1).await?;
    let swept = hold_call(&state, &owner, &context_id, 1).await?;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;

    let (status, late) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{decided_late}/decision"),
            bound(&state, &decided_late, "allow").await?,
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{late}");
    assert_eq!(late["recording"], "expired");
    assert_eq!(late["outcome"]["kind"], "timed_out");

    assert!(state.approvals.expire_due(100).await? >= 1);
    let (status, after) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{swept}/decision"),
            bound(&state, &swept, "allow").await?,
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after["recording"], "expired");
    assert_eq!(after["outcome"]["kind"], "timed_out");

    let log = serde_json::to_string(
        &state
            .sessions
            .client_events_after(&context_id, None, 100)
            .await?,
    )?;
    assert_eq!(log.matches("timed_out").count(), 2, "{log}");
    let (_, pending) = send(state.approvals_as(&owner), empty_get("/")).await?;
    assert_eq!(pending["approvals"], json!([]));
    Ok(())
}

#[tokio::test]
async fn allow_for_session_grants_the_tool_in_that_session_only() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "approvals-grant")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let context_id = remote_session(&state, &owner).await?;
    let elsewhere = remote_session(&state, &owner).await?;
    let call_id = hold_call(&state, &owner, &context_id, 900).await?;
    let (status, granted) = send(
        state.approvals_as(&owner),
        json_post(
            &format!("/{call_id}/decision"),
            bound(&state, &call_id, "allow_for_session").await?,
        ),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{granted}");
    assert_eq!(granted["outcome"]["kind"], "allowed_for_session");
    assert!(
        state
            .sessions
            .tool_granted(&context_id, "fetch_page")
            .await?
    );
    assert!(
        !state
            .sessions
            .tool_granted(&elsewhere, "fetch_page")
            .await?
    );
    state
        .sessions
        .update_state(&context_id, SessionState::Completed)
        .await?;
    assert!(
        !state
            .sessions
            .tool_granted(&context_id, "fetch_page")
            .await?,
        "a grant ends with its session"
    );
    Ok(())
}

fn reserved(name: &str, value: Value) -> AgUiEvent {
    AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
            name: name.to_owned(),
            value,
        })),
    }
}

#[tokio::test]
async fn a_device_publishes_reserved_events_only_for_its_own_held_calls() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let victim = seed_admin_credential(&pool, "device-reserved-victim")
        .await?
        .user_id;
    let attacker = seed_admin_credential(&pool, "device-reserved-attacker")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let held_in = remote_session(&state, &victim).await?;
    let call_id = hold_call(&state, &victim, &held_in, 900).await?;
    let local = device_session(&state, &attacker).await?;
    let at = |seq: u64, event: AgUiEvent| SessionEvent {
        seq: SessionCursor(seq),
        turn: TurnIndex(0),
        event,
    };
    let view = state.approvals.view(&victim, &call_id).await?;
    let forged = reserved(
        "approval_requested",
        json!({ "approval": serde_json::to_value(&view)? }),
    );
    assert!(
        state
            .sessions
            .append(&local, &[at(0, forged)])
            .await
            .is_err(),
        "a device cannot publish another session's held call"
    );
    let opened = reserved(
        "session_opened",
        json!({ "mode": "sandboxed", "provenance": { "kind": "instance" } }),
    );
    assert!(
        state
            .sessions
            .append(&local, &[at(0, opened)])
            .await
            .is_err()
    );
    let (status, _) = send(
        state.approvals_as(&attacker),
        empty_get(&format!("/{call_id}")),
    )
    .await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        state
            .approvals
            .view(&victim, &call_id)
            .await?
            .session
            .map(|session| session.context_id),
        Some(held_in)
    );

    let own_call = hold_call(&state, &attacker, &local, 900).await?;
    let own_view = state.approvals.view(&attacker, &own_call).await?;
    let own = reserved(
        "approval_requested",
        json!({ "approval": serde_json::to_value(&own_view)? }),
    );
    assert_eq!(state.sessions.append(&local, &[at(0, own)]).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn control_reaches_the_sessions_device_and_needs_a_runtime_otherwise() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "sessions-control")
        .await?
        .user_id;
    let state = mount(&pool)?;
    let local = device_session(&state, &owner).await?;
    let remote = remote_session(&state, &owner).await?;
    let steer = json!({ "command": {
        "kind": "steer",
        "message_id": uuid::Uuid::new_v4().to_string(),
        "text": "use the staging host",
    } });
    let (status, _) = send(
        state.sessions_as(&owner),
        json_post(&format!("/{local}/control"), steer.clone()),
    )
    .await?;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = send(
        state.sessions_as(&owner),
        json_post(&format!("/{remote}/control"), steer),
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "no runtime on this node takes control of an instance session"
    );
    Ok(())
}
