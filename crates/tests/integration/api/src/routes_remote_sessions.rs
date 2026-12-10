//! `POST /api/v1/sessions/remote` and `GET /api/v1/sessions/modes` with the
//! `Remote` runtime mounted over a scripted role: a phone sees only `Remote`,
//! a started session's stream follows the role to completion, its held call is
//! decided once by its owner and the decision reaches the role, the list
//! filters by mode and state, and a node that cannot start the isolation level
//! or an owner at the cap is refused. A role that writes past the session's
//! bound is killed and its session recorded failed with the reason, and a
//! checkout on a node with no cgroup parent is refused before it is fetched.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use axum::{Extension, Router};
use chrono::Utc;
use http::StatusCode;
use serde_json::{Value, json};
use systemprompt_agent_runs::approvals::{ApprovalLinkRepository, DecisionPolicy};
use systemprompt_agent_runs::credentials::RunCredentialService;
use systemprompt_agent_runs::remote::{
    HeldTargets, RemoteRunParts, RoleEnd, RoleGuard, RoleLaunch, RoleLauncher, RoleNotRevoked,
    RoleProcess, SessionDirs, sweep_abandoned,
};
use systemprompt_agent_runs::repository::RunCredentialRepositories;
use systemprompt_agent_runs::schedules::{ScheduleAgents, ScheduleRepository, ScheduleService};
use systemprompt_agent_runs::sessions::SessionRepository;
use systemprompt_agent_runs::{
    ApprovalDecider, ApprovalService, RemoteRunHandler, RemoteRuntimeConfig, RemoteSessions,
    SessionService,
};
use systemprompt_agent_runs_entry::http::sessions::{approval_routes, session_routes};
use systemprompt_database::DbPool;
use systemprompt_extension::router::{AgentCatalog, DynAgentCatalog};
use systemprompt_governance::policy::{
    ApprovalRepository, GovernanceConfig, GovernanceEngine, PolicyCatalog,
};
use systemprompt_identifiers::engine::{IdClock, PermissionId, SessionId as EngineSessionId};
use systemprompt_identifiers::{
    AgentName, CallId, ContextId, InstanceId, MessageId, ModelId, UserId,
};
use systemprompt_manifest::profile::RemoteProfile;
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, MessageRole, TextMessageContentPayload,
    TextMessageEndPayload, TextMessageStartPayload,
};
use systemprompt_models::ai::EffortLevel;
use systemprompt_models::bridge::manifest::AgentEntry;
use systemprompt_models::sessions::{
    AGENT_NOT_AVAILABLE, EngineChangedPayload, ModeAvailability, ModeUnavailable,
    REMOTE_USER_AT_LIMIT, RemoteIsolation, RemoteReply, RemoteRoleControl, RemoteRoleLine,
    RemoteRoleOutcome, SessionCustomEvent, role_purpose,
};
use systemprompt_test_fixtures::{
    fixture_kernel, fixture_notification_sink, fixture_services_view, seed_admin_credential,
    seed_user_row_with_roles,
};
use systemprompt_traits::{BackgroundTasks, ConfigWatch, Dependencies};
use systemprompt_users::UserRepository;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::Notify;
use tower::ServiceExt;

use super::common::{body_to_string, empty_get, json_post, request_context, setup_ctx};

const EVIDENCE_ENV: &str = "S4B2_EVIDENCE";
const PER_NODE_SESSIONS: u32 = 4;

pub(super) type Replies = Arc<Mutex<Vec<RemoteRoleControl>>>;
pub(super) type Ends = Arc<Mutex<Vec<RoleEnd>>>;
pub(super) type Launches = Arc<Mutex<Vec<Launched>>>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Script {
    #[default]
    Finish,
    TurnEnd,
    AskThenTurnEnd,
    HoldThroughTurnEnd,
    LeaveFirstSteer,
    TakeSteerOnResume,
}

#[derive(Debug, Clone)]
pub(super) enum ResumeFault {
    Unavailable,
    FailAfter(Arc<Notify>),
    FailOnce(Arc<std::sync::atomic::AtomicBool>),
}

#[derive(Debug, Clone)]
pub(super) struct Launched {
    pub(super) resume: Option<EngineSessionId>,
    pub(super) data_root: PathBuf,
    pub(super) data_kept: bool,
    pub(super) prompt: String,
    pub(super) model: Option<ModelId>,
    pub(super) effort: Option<EffortLevel>,
    pub(super) resume_agent: Option<AgentName>,
    pub(super) failed: bool,
}

struct ScriptedRole {
    available: bool,
    replies: Replies,
    prelude: Vec<RemoteRoleLine>,
    call_id: Option<CallId>,
    revoke_fails: bool,
    writes: Option<usize>,
    ends: Ends,
    script: Script,
    launches: Launches,
    gate: Option<Arc<Notify>>,
    resume_fault: Option<ResumeFault>,
}

struct ScriptGuard {
    task: tokio::task::JoinHandle<()>,
    revoke_fails: bool,
    ends: Ends,
}

#[async_trait]
impl RoleGuard for ScriptGuard {
    async fn finish(self: Box<Self>, end: RoleEnd) -> Result<(), RoleNotRevoked> {
        self.ends.lock().expect("ends").push(end);
        if end == RoleEnd::Kill {
            self.task.abort();
        }
        let _ = tokio::time::timeout(Duration::from_secs(5), self.task).await;
        if self.revoke_fails {
            return Err(RoleNotRevoked(Box::new(std::io::Error::other(
                "the scripted revoker failed",
            ))));
        }
        Ok(())
    }
}

fn text(id: &str, words: &str) -> Vec<RemoteRoleLine> {
    let message_id = MessageId::new(id);
    let now = Utc::now();
    [
        AgUiEvent::TextMessageStart {
            timestamp: now,
            payload: TextMessageStartPayload {
                message_id: message_id.clone(),
                role: MessageRole::Assistant,
            },
        },
        AgUiEvent::TextMessageContent {
            timestamp: now,
            payload: TextMessageContentPayload {
                message_id: message_id.clone(),
                delta: words.to_owned(),
            },
        },
        AgUiEvent::TextMessageEnd {
            timestamp: now,
            payload: TextMessageEndPayload { message_id },
        },
    ]
    .into_iter()
    .map(|event| RemoteRoleLine::Event { event })
    .collect()
}

async fn emit(out: &mut DuplexStream, lines: &[RemoteRoleLine]) {
    for line in lines {
        let mut bytes = serde_json::to_vec(line).expect("role line encodes");
        bytes.push(b'\n');
        out.write_all(&bytes).await.expect("role writes");
    }
}

fn asked(call_id: CallId) -> RemoteRoleLine {
    RemoteRoleLine::ApprovalAsked {
        call_id,
        permission_id: PermissionId::mint(&IdClock::new()),
        tool: "bash".to_owned(),
        title: "ls".to_owned(),
        input: json!({ "command": "ls" }),
        target: None,
    }
}

async fn turn(
    mut out: DuplexStream,
    input: DuplexStream,
    nth: usize,
    session: EngineSessionId,
    gate: Option<Arc<Notify>>,
) {
    let _input = input;
    emit(
        &mut out,
        &text(&format!("m-turn-{nth}"), "The turn is done."),
    )
    .await;
    emit(
        &mut out,
        &[RemoteRoleLine::TurnEnded { session, steers: 0 }],
    )
    .await;
    if let Some(gate) = gate {
        gate.notified().await;
    }
}

async fn hold(
    mut out: DuplexStream,
    input: DuplexStream,
    call_id: CallId,
    session: EngineSessionId,
) {
    let mut input = BufReader::new(input).lines();
    emit(
        &mut out,
        &[
            asked(call_id),
            RemoteRoleLine::TurnEnded { session, steers: 0 },
        ],
    )
    .await;
    emit(&mut out, &text("m-after", "Still holding the call.")).await;
    let _ = input.next_line().await;
}

async fn steered(
    mut out: DuplexStream,
    input: DuplexStream,
    session: EngineSessionId,
    replies: Replies,
    takes: bool,
) {
    let mut input = BufReader::new(input).lines();
    emit(&mut out, &text("m-steered", "Working on it.")).await;
    let mut steers = 0;
    if let Ok(Ok(Some(line))) =
        tokio::time::timeout(Duration::from_secs(5), input.next_line()).await
    {
        let control: RemoteRoleControl = serde_json::from_str(&line).expect("control decodes");
        replies.lock().expect("replies").push(control);
        steers = u32::from(takes);
    }
    emit(&mut out, &[RemoteRoleLine::TurnEnded { session, steers }]).await;
}

async fn script(
    mut out: DuplexStream,
    input: DuplexStream,
    call_id: CallId,
    replies: Replies,
    prelude: Vec<RemoteRoleLine>,
    last: RemoteRoleLine,
) {
    let mut input = BufReader::new(input).lines();
    emit(&mut out, &prelude).await;
    emit(&mut out, &text("m-1", "I will list the workspace.")).await;
    emit(&mut out, &[asked(call_id)]).await;
    let Ok(Some(line)) = input.next_line().await else {
        return;
    };
    let control: RemoteRoleControl = serde_json::from_str(&line).expect("control decodes");
    let allowed = matches!(
        control,
        RemoteRoleControl::Reply {
            reply: RemoteReply::Once,
            ..
        }
    );
    replies.lock().expect("replies").push(control);
    let words = if allowed {
        "The workspace is empty."
    } else {
        "Not run."
    };
    emit(&mut out, &text("m-2", words)).await;
    emit(&mut out, &[last]).await;
}

// Why: a re-launch is handed the changes from the latest baseline and ends
// the session as state lost without one, so a first launch writes one.
fn baseline() -> RemoteRoleLine {
    let custom = SessionCustomEvent::EngineChanged(EngineChangedPayload {
        change: Some(json!({ "change": "project_deleted", "row": { "id": "project-scripted" } })),
        baseline: true,
    });
    let generic: GenericCustomPayload =
        serde_json::from_value(serde_json::to_value(&custom).expect("custom")).expect("generic");
    RemoteRoleLine::Event {
        event: AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(generic)),
        },
    }
}

fn finished() -> RemoteRoleLine {
    RemoteRoleLine::Finished {
        outcome: RemoteRoleOutcome::Completed,
        message: None,
    }
}

#[async_trait]
impl RoleLauncher for ScriptedRole {
    fn isolation(&self, _level: RemoteIsolation) -> ModeAvailability {
        let relaunch_refused = matches!(self.resume_fault, Some(ResumeFault::Unavailable))
            && !self.launches.lock().expect("launches").is_empty();
        if self.available && !relaunch_refused {
            ModeAvailability::Available
        } else {
            ModeAvailability::Unavailable {
                reason: ModeUnavailable::NoSandboxBackend,
            }
        }
    }

    async fn start(
        &self,
        launch: RoleLaunch<'_>,
    ) -> Result<RoleProcess, systemprompt_agent_runs::RemoteStartError> {
        assert!(launch.workspace.is_dir(), "the workspace is provisioned");
        if let Some(bytes) = self.writes {
            std::fs::write(launch.workspace.join("written.bin"), vec![0u8; bytes])
                .expect("the role writes into its workspace");
        }
        let (mut role_out, instance_in) = tokio::io::duplex(64 * 1024);
        let (instance_out, role_in) = tokio::io::duplex(64 * 1024);
        let call_id = self
            .call_id
            .clone()
            .unwrap_or_else(|| CallId::new(format!("call-{}", launch.context_id)));
        let nth = self.record_launch(&launch);
        if let (Some(ResumeFault::FailAfter(gate)), Some(_)) = (&self.resume_fault, launch.resume) {
            gate.notified().await;
            self.mark_failed();
            return Err(systemprompt_agent_runs::RemoteStartError::Launch(Box::new(
                std::io::Error::other("the scripted re-launch failed"),
            )));
        }
        if let (Some(ResumeFault::FailOnce(armed)), Some(_)) = (&self.resume_fault, launch.resume)
            && armed.swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            self.mark_failed();
            return Err(systemprompt_agent_runs::RemoteStartError::Launch(Box::new(
                std::io::Error::other("the scripted re-launch failed once"),
            )));
        }
        let session = launch
            .resume
            .cloned()
            .unwrap_or_else(|| EngineSessionId::mint(&IdClock::new()));
        if launch.resume.is_none() {
            emit(&mut role_out, &[baseline()]).await;
        }
        let replies = Arc::clone(&self.replies);
        let prelude = self.prelude.clone();
        let task = match self.script {
            Script::Finish => tokio::spawn(script(
                role_out,
                role_in,
                call_id,
                replies,
                prelude,
                finished(),
            )),
            Script::AskThenTurnEnd => tokio::spawn(script(
                role_out,
                role_in,
                call_id,
                replies,
                prelude,
                RemoteRoleLine::TurnEnded { session, steers: 0 },
            )),
            Script::TurnEnd => {
                let gate = self.gate.clone().filter(|_| launch.resume.is_none());
                tokio::spawn(turn(role_out, role_in, nth, session, gate))
            },
            Script::HoldThroughTurnEnd => tokio::spawn(hold(role_out, role_in, call_id, session)),
            Script::LeaveFirstSteer if launch.resume.is_none() => {
                tokio::spawn(steered(role_out, role_in, session, replies, false))
            },
            Script::TakeSteerOnResume if launch.resume.is_some() => {
                tokio::spawn(steered(role_out, role_in, session, replies, true))
            },
            Script::LeaveFirstSteer | Script::TakeSteerOnResume => {
                tokio::spawn(turn(role_out, role_in, nth, session, None))
            },
        };
        Ok(RoleProcess {
            output: Box::new(BufReader::new(instance_in)),
            input: Box::new(instance_out),
            guard: Box::new(ScriptGuard {
                task,
                revoke_fails: self.revoke_fails,
                ends: Arc::clone(&self.ends),
            }),
        })
    }
}

impl ScriptedRole {
    fn record_launch(&self, launch: &RoleLaunch<'_>) -> usize {
        let data_kept =
            std::fs::read_dir(launch.data_root).is_ok_and(|mut dir| dir.next().is_some());
        let mut launches = self.launches.lock().expect("launches");
        launches.push(Launched {
            resume: launch.resume.cloned(),
            data_root: launch.data_root.to_path_buf(),
            data_kept,
            prompt: launch.prompt.to_owned(),
            model: launch.model.cloned(),
            effort: launch.effort.cloned(),
            resume_agent: launch.resume_agent.cloned(),
            failed: false,
        });
        let nth = launches.len();
        drop(launches);
        if self.script != Script::Finish {
            std::fs::create_dir_all(launch.data_root).expect("the role opens its data root");
            std::fs::write(launch.data_root.join(format!("turn-{nth}")), b"kept")
                .expect("the role writes into its data root");
        }
        nth
    }

    fn mark_failed(&self) {
        let mut launches = self.launches.lock().expect("launches");
        if let Some(last) = launches.last_mut() {
            last.failed = true;
        }
    }
}

pub(super) struct Remote {
    sessions_router: Router,
    approvals_router: Router,
    pub(super) replies: Replies,
    pub(super) ends: Ends,
    pub(super) launches: Launches,
    pub(super) handler: RemoteRunHandler,
    pub(super) config: RemoteRuntimeConfig,
    _root: tempfile::TempDir,
    _kernel: Arc<systemprompt_runtime::Kernel>,
}

impl Remote {
    pub(super) fn sessions_as(&self, user: &UserId) -> Router {
        self.sessions_router
            .clone()
            .layer(Extension(request_context(user.as_str())))
    }

    pub(super) fn approvals_as(&self, user: &UserId) -> Router {
        self.approvals_router
            .clone()
            .layer(Extension(request_context(user.as_str())))
    }

    pub(super) fn sessions_with(&self, user: &UserId, purpose: &str) -> Router {
        self.sessions_router.clone().layer(Extension(
            request_context(user.as_str()).with_caller_purpose(purpose.to_owned()),
        ))
    }

    fn approvals_with(&self, user: &UserId, purpose: &str) -> Router {
        self.approvals_router.clone().layer(Extension(
            request_context(user.as_str()).with_caller_purpose(purpose.to_owned()),
        ))
    }
}

#[derive(Default)]
pub(super) struct Mount {
    pub(super) unavailable: bool,
    pub(super) per_user: Option<u32>,
    pub(super) per_node: Option<u32>,
    pub(super) script: Script,
    pub(super) gate: Option<Arc<Notify>>,
    pub(super) resume_fault: Option<ResumeFault>,
    pub(super) disabled: bool,
    pub(super) prelude: Vec<RemoteRoleLine>,
    pub(super) call_id: Option<CallId>,
    pub(super) policy: Option<DecisionPolicy>,
    pub(super) revoke_fails: bool,
    pub(super) writes: Option<usize>,
    pub(super) written_bytes: Option<u64>,
    pub(super) agents: Option<DynAgentCatalog>,
}

fn mount(pool: &DbPool, available: bool, per_user: u32) -> Result<Remote> {
    mount_with(
        pool,
        Mount {
            unavailable: !available,
            per_user: Some(per_user),
            ..Mount::default()
        },
    )
}

pub(super) fn mount_with(pool: &DbPool, mount: Mount) -> Result<Remote> {
    let Mount {
        unavailable,
        per_user,
        per_node,
        script,
        gate,
        resume_fault,
        disabled,
        prelude,
        call_id,
        policy,
        revoke_fails,
        writes,
        written_bytes,
        agents,
    } = mount;
    let available = !unavailable;
    let per_user = per_user.unwrap_or(2);
    let enabled = !disabled;
    let root = tempfile::tempdir()?;
    let mut config = RemoteRuntimeConfig::provisional(root.path(), InstanceId::new("test-node"))
        .with_operator(&RemoteProfile {
            enabled,
            per_user_sessions: per_user,
            per_node_sessions: per_node.unwrap_or(PER_NODE_SESSIONS),
            ..RemoteProfile::default()
        });
    let running = RemoteSessions::new(config.per_node_sessions);
    let sessions = SessionService::new(
        SessionRepository::new(pool),
        Some(Arc::new(running.clone())),
    );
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
    let policy = match policy {
        Some(policy) => policy,
        None => super::routes_sessions::permitting()?,
    };
    let decider = ApprovalDecider::new(approvals.clone(), policy);
    if let Some(bound) = written_bytes {
        config.written_bytes = bound;
    }
    let replies: Replies = Arc::default();
    let ends: Ends = Arc::default();
    let launches: Launches = Arc::default();
    let kept = config.clone();
    let remote = RemoteRunHandler::new(RemoteRunParts {
        config,
        sessions: sessions.clone(),
        approvals: approvals.clone(),
        store,
        running,
        launcher: Some(Arc::new(ScriptedRole {
            available,
            replies: Arc::clone(&replies),
            prelude,
            call_id,
            revoke_fails,
            writes,
            ends: Arc::clone(&ends),
            script,
            launches: Arc::clone(&launches),
            gate,
            resume_fault,
        })),
        targets: HeldTargets::new(fixture_services_view()),
        tasks: BackgroundTasks::default(),
        schedule_notices: None,
        agent_prompt: None,
        agent_override: None,
    });
    let seed = Dependencies::default()
        .with(Arc::clone(pool))
        .with(sessions)
        .with(approvals)
        .with(decider)
        .with(ScheduleService::new(
            ScheduleRepository::new(pool),
            Some(remote.clone()),
            ScheduleAgents::new(
                Arc::new(crate::session_schedule_agents::FixtureAgents),
                Arc::new(UserRepository::new(pool)),
            ),
        ))
        .with(remote.clone());
    let seed = match agents {
        Some(agents) => seed.with(agents),
        None => seed,
    };
    let kernel = Arc::new(fixture_kernel(pool, seed));
    let merge = |set: systemprompt_extension::router::RouteSet| -> Result<Router> {
        Ok(set
            .materialize(&kernel.resolved())?
            .into_iter()
            .fold(Router::new(), Router::merge))
    };
    Ok(Remote {
        sessions_router: merge(session_routes())?,
        approvals_router: merge(approval_routes())?,
        replies,
        ends,
        launches,
        handler: remote,
        config: kept,
        _root: root,
        _kernel: kernel,
    })
}

pub(super) struct Transcript(pub(super) Vec<String>);

impl Transcript {
    fn note(&mut self, request: &str, status: StatusCode, body: &str) {
        self.0.push(format!("> {request}\n< {status}\n{body}\n"));
    }

    fn save(&self, name: &str) -> Result<()> {
        if let Some(dir) = std::env::var_os(EVIDENCE_ENV) {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(std::path::Path::new(&dir).join(name), self.0.join("\n"))?;
        }
        Ok(())
    }
}

pub(super) async fn send(
    app: Router,
    req: http::Request<axum::body::Body>,
    log: &mut Transcript,
) -> Result<(StatusCode, Value)> {
    let line = format!("{} {}", req.method(), req.uri());
    let resp = app.oneshot(req).await?;
    let (status, body) = body_to_string(resp).await?;
    log.note(&line, status, &body);
    Ok((status, serde_json::from_str(&body).unwrap_or(Value::Null)))
}

pub(super) async fn pending_call(
    remote: &Remote,
    owner: &UserId,
    log: &mut Transcript,
) -> Result<String> {
    for _ in 0..100 {
        let (status, body) = send(
            remote.approvals_as(owner),
            empty_get("/"),
            &mut Transcript(Vec::new()),
        )
        .await?;
        assert_eq!(status, StatusCode::OK, "{body}");
        let held = &body["approvals"][0];
        if let (Some(call), true) = (held["call_id"].as_str(), held["context_id"].is_string()) {
            log.note("GET /api/v1/approvals", status, &body.to_string());
            return Ok(call.to_owned());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    anyhow::bail!("no approval was held")
}

/// An allow of `kind` naming the hash the held call's view shows, as a
/// client that was shown the call sends it.
pub(super) async fn bound(
    remote: &Remote,
    owner: &UserId,
    call: &str,
    kind: &str,
) -> Result<Value> {
    let (status, view) = send(
        remote.approvals_as(owner),
        empty_get(&format!("/{call}")),
        &mut Transcript(Vec::new()),
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{view}");
    Ok(json!({ "decision": { "kind": kind }, "input_hash": view["input_hash"] }))
}

pub(super) fn start_body() -> Value {
    json!({
        "message_id": MessageId::generate().as_str(),
        "agent": "developer_agent",
        "prompt": "List the workspace",
        "workspace": { "kind": "none" },
    })
}

#[tokio::test]
async fn a_phone_starts_a_remote_session_follows_it_and_decides_its_approval() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-proof-owner")
        .await?
        .user_id;
    let remote = mount(&pool, true, 2)?;
    let mut log = Transcript(Vec::new());

    let (status, modes) = send(
        remote.sessions_as(&owner),
        empty_get("/modes?surface=phone"),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{modes}");
    assert_eq!(
        modes["modes"][0]["availability"]["reason"],
        "not_on_this_surface"
    );
    assert_eq!(
        modes["modes"][1]["availability"]["reason"],
        "not_on_this_surface"
    );
    assert_eq!(modes["modes"][2]["availability"]["state"], "available");

    let (status, started) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    assert_eq!(started["mode"], "remote");
    assert_eq!(started["isolation"], "sandbox");
    let context_id = started["context_id"]
        .as_str()
        .expect("context id")
        .to_owned();

    let call_id = pending_call(&remote, &owner, &mut log).await?;
    assert_eq!(call_id, format!("call-{context_id}"));
    let (status, listed) = send(
        remote.sessions_as(&owner),
        empty_get("/?modes=remote&states=awaiting_approval"),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["sessions"][0]["context_id"], context_id.as_str());
    assert_eq!(listed["sessions"][0]["pending_approvals"], 1);

    let decide = format!("/{call_id}/decision");
    let (status, decided) = send(
        remote.approvals_as(&owner),
        json_post(&decide, bound(&remote, &owner, &call_id, "allow").await?),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{decided}");
    assert_eq!(decided["recording"], "recorded");
    let (_, again) = send(
        remote.approvals_as(&owner),
        json_post(&decide, json!({ "decision": { "kind": "deny" } })),
        &mut log,
    )
    .await?;
    assert_eq!(again["recording"], "already_decided");

    let uri = format!("/{context_id}/stream");
    let resp = tokio::time::timeout(
        Duration::from_secs(20),
        body_to_string(remote.sessions_as(&owner).oneshot(empty_get(&uri)).await?),
    )
    .await??;
    log.note(&format!("GET {uri}"), resp.0, &resp.1);
    assert_eq!(resp.0, StatusCode::OK, "{}", resp.1);
    assert!(resp.1.contains("The workspace is empty."), "{}", resp.1);
    assert!(resp.1.contains("I will list the workspace."), "{}", resp.1);

    let (_, done) = send(
        remote.sessions_as(&owner),
        empty_get(&format!("/{context_id}")),
        &mut log,
    )
    .await?;
    assert_eq!(done["summary"]["state"], "completed", "{done}");
    let (_, local) = send(
        remote.sessions_as(&owner),
        empty_get("/?modes=sandboxed"),
        &mut log,
    )
    .await?;
    assert_eq!(local["sessions"], json!([]));
    let replies = remote.replies.lock().expect("replies").clone();
    assert!(matches!(
        replies.as_slice(),
        [RemoteRoleControl::Reply {
            reply: RemoteReply::Once,
            ..
        }]
    ));
    log.save("proof-transcript.txt")
}

#[tokio::test]
async fn remote_is_off_until_the_instance_turns_it_on() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-off-owner")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            disabled: true,
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let (_, modes) = send(
        remote.sessions_as(&owner),
        empty_get("/modes?surface=phone"),
        &mut log,
    )
    .await?;
    assert_eq!(
        modes["modes"][2]["availability"]["reason"],
        "not_enabled_on_this_instance"
    );
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (_, listed) = send(
        remote.sessions_as(&owner),
        empty_get("/?modes=remote"),
        &mut log,
    )
    .await?;
    assert_eq!(listed["sessions"], json!([]));
    Ok(())
}

#[tokio::test]
async fn an_isolation_level_the_node_cannot_start_is_refused_not_downgraded() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-refused-owner")
        .await?
        .user_id;
    let remote = mount(&pool, false, 2)?;
    let mut log = Transcript(Vec::new());
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    let (_, modes) = send(
        remote.sessions_as(&owner),
        empty_get("/modes?surface=desktop"),
        &mut log,
    )
    .await?;
    assert_eq!(modes["modes"][0]["availability"]["state"], "available");
    assert_eq!(
        modes["modes"][2]["availability"]["reason"],
        "no_sandbox_backend"
    );
    let (_, listed) = send(
        remote.sessions_as(&owner),
        empty_get("/?modes=remote"),
        &mut log,
    )
    .await?;
    assert_eq!(listed["sessions"], json!([]));
    Ok(())
}

#[tokio::test]
async fn an_owner_at_the_per_user_cap_is_refused_and_bundles_are_not_provisioned() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-capped-owner")
        .await?
        .user_id;
    let remote = mount(&pool, true, 1)?;
    let mut log = Transcript(Vec::new());
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["error_key"], REMOTE_USER_AT_LIMIT, "{body}");
    assert_eq!(body["at_limit"], json!({ "held": 1, "limit": 1 }), "{body}");
    let bundle = json!({
        "message_id": MessageId::generate().as_str(),
        "agent": "developer_agent",
        "prompt": "x",
        "workspace": { "kind": "uploaded_bundle", "upload_ids": [] },
    });
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", bundle.clone()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    let under_cap = seed_admin_credential(&pool, "remote-bundle-owner")
        .await?
        .user_id;
    let (status, body) = send(
        remote.sessions_as(&under_cap),
        json_post("/remote", bundle),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = send(
        remote.sessions_as(&owner),
        empty_get("/modes?surface=watch"),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    Ok(())
}

#[tokio::test]
async fn a_configured_per_user_cap_of_three_admits_the_third_and_refuses_the_fourth() -> Result<()>
{
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-capped-three")
        .await?
        .user_id;
    let remote = mount(&pool, true, 3)?;
    assert_eq!(remote.config.per_user_sessions, 3);
    let mut log = Transcript(Vec::new());
    for _ in 0..3 {
        let (status, body) = send(
            remote.sessions_as(&owner),
            json_post("/remote", start_body()),
            &mut log,
        )
        .await?;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["error_key"], REMOTE_USER_AT_LIMIT, "{body}");
    assert_eq!(body["at_limit"], json!({ "held": 3, "limit": 3 }), "{body}");
    Ok(())
}

pub(super) async fn started(
    remote: &Remote,
    owner: &UserId,
    log: &mut Transcript,
) -> Result<String> {
    let (status, body) = send(
        remote.sessions_as(owner),
        json_post("/remote", start_body()),
        log,
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    Ok(body["context_id"].as_str().unwrap_or_default().to_owned())
}

pub(super) async fn session_state(
    remote: &Remote,
    owner: &UserId,
    context_id: &str,
) -> Result<Value> {
    let (_, detail) = send(
        remote.sessions_as(owner),
        empty_get(&format!("/{context_id}")),
        &mut Transcript(Vec::new()),
    )
    .await?;
    Ok(detail["summary"]["state"].clone())
}

async fn until_ended(remote: &Remote, owner: &UserId, context_id: &str) -> Result<Value> {
    for _ in 0..100 {
        let state = session_state(remote, owner, context_id).await?;
        if !matches!(state.as_str(), Some("running" | "awaiting_approval")) {
            return Ok(state);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    anyhow::bail!("the session did not end")
}

fn forged_request(call_id: &str) -> RemoteRoleLine {
    RemoteRoleLine::Event {
        event: AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
                name: "approval_requested".to_owned(),
                value: json!({ "approval": { "call_id": call_id } }),
            })),
        },
    }
}

async fn forged_events(pool: &DbPool, context_id: &str) -> Result<i64> {
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM session_events WHERE context_id = $1 AND custom_name LIKE 'approval_%' \
         AND event #>> '{value,approval,tool}' IS NULL",
    )
    .bind(context_id)
    .fetch_one(pool.write_pool().as_ref())
    .await?;
    Ok(count)
}

#[tokio::test]
async fn a_role_credential_reaches_no_session_or_approval_route() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-role-scope-owner")
        .await?
        .user_id;
    let remote = mount(&pool, true, 2)?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    let call = pending_call(&remote, &owner, &mut log).await?;
    let purpose = role_purpose(&ContextId::try_new(context_id.as_str())?);
    let allow = bound(&remote, &owner, &call, "allow").await?;
    let decide = || json_post(&format!("/{call}/decision"), allow.clone());
    let (status, body) = send(remote.approvals_with(&owner, &purpose), decide(), &mut log).await?;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the role cannot answer its own call: {body}"
    );
    for path in ["/", &format!("/{call}")] {
        let (status, _) = send(
            remote.approvals_with(&owner, &purpose),
            empty_get(path),
            &mut log,
        )
        .await?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    let (status, _) = send(
        remote.sessions_with(&owner, &purpose),
        empty_get("/"),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = send(
        remote.sessions_with(&owner, &purpose),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the role cannot start another session"
    );
    let (status, _) = send(
        remote.approvals_with(&owner, "farm:other-run"),
        decide(),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "no agent credential decides");
    let (status, body) = send(remote.approvals_as(&owner), decide(), &mut log).await?;
    assert_eq!(status, StatusCode::OK, "{body}");
    Ok(())
}

#[tokio::test]
async fn a_reserved_event_from_the_role_is_dropped_and_claims_no_call() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let victim = seed_admin_credential(&pool, "remote-forge-victim")
        .await?
        .user_id;
    let attacker = seed_admin_credential(&pool, "remote-forge-attacker")
        .await?
        .user_id;
    let honest = mount(&pool, true, 2)?;
    let mut log = Transcript(Vec::new());
    started(&honest, &victim, &mut log).await?;
    let call = pending_call(&honest, &victim, &mut log).await?;
    let forging = mount_with(
        &pool,
        Mount {
            prelude: vec![forged_request(&call)],
            ..Mount::default()
        },
    )?;
    let forged_in = started(&forging, &attacker, &mut log).await?;
    pending_call(&forging, &attacker, &mut log).await?;
    assert_eq!(
        forged_events(&pool, &forged_in).await?,
        0,
        "the forged event was recorded"
    );
    let (status, _) = send(
        forging.approvals_as(&attacker),
        empty_get(&format!("/{call}")),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        forging.approvals_as(&attacker),
        json_post(
            &format!("/{call}/decision"),
            json!({ "decision": { "kind": "allow" } }),
        ),
        &mut log,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the attacker cannot decide the victim's call"
    );
    let (status, view) = send(
        honest.approvals_as(&victim),
        empty_get(&format!("/{call}")),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_ne!(view["context_id"], forged_in.as_str());
    Ok(())
}

#[tokio::test]
async fn a_colliding_call_id_is_refused_and_its_holder_keeps_it() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let victim = seed_admin_credential(&pool, "remote-collide-victim")
        .await?
        .user_id;
    let attacker = seed_admin_credential(&pool, "remote-collide-attacker")
        .await?
        .user_id;
    let honest = mount(&pool, true, 2)?;
    let mut log = Transcript(Vec::new());
    let held_in = started(&honest, &victim, &mut log).await?;
    let call = pending_call(&honest, &victim, &mut log).await?;
    let colliding = mount_with(
        &pool,
        Mount {
            call_id: Some(CallId::new(call.as_str())),
            ..Mount::default()
        },
    )?;
    let collided_in = started(&colliding, &attacker, &mut log).await?;
    assert_eq!(
        until_ended(&colliding, &attacker, &collided_in).await?,
        "failed"
    );
    let why = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM session_events WHERE context_id = $1 \
         AND event_type = 'RUN_ERROR' AND event::text LIKE '%role_failed%'",
    )
    .bind(&collided_in)
    .fetch_one(pool.write_pool().as_ref())
    .await?;
    assert_eq!(why, 1, "a failed session records why it stopped");
    let (status, _) = send(
        colliding.approvals_as(&attacker),
        empty_get(&format!("/{call}")),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, view) = send(
        honest.approvals_as(&victim),
        empty_get(&format!("/{call}")),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["context_id"], held_in.as_str());
    Ok(())
}

fn denying(tool: &str) -> Result<DecisionPolicy> {
    let yaml = format!(
        "governance:\n  policies:\n    - id: tool_blocklist\n      patterns: [\"{tool}\"]\n"
    );
    let engine = GovernanceEngine::from_config(
        &GovernanceConfig::parse(&yaml)?,
        &PolicyCatalog::builtin(),
        None,
    )?;
    Ok(DecisionPolicy::new(ConfigWatch::new(engine)))
}

#[tokio::test]
async fn a_person_cannot_allow_a_call_governance_denies() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = UserId::new(format!("remote-policy-{}", uuid::Uuid::new_v4()));
    seed_user_row_with_roles(
        &pool,
        &owner,
        &format!("{owner}@remote.test"),
        &["user".to_owned()],
    )
    .await?;
    let remote = mount_with(
        &pool,
        Mount {
            policy: Some(denying("bash")?),
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    started(&remote, &owner, &mut log).await?;
    let call = pending_call(&remote, &owner, &mut log).await?;
    let (status, body) = send(
        remote.approvals_as(&owner),
        json_post(
            &format!("/{call}/decision"),
            bound(&remote, &owner, &call, "allow").await?,
        ),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        body["error_key"], "approval_policy_denied",
        "a policy refusal has its own key: {body}"
    );
    let (status, body) = send(
        remote.approvals_as(&owner),
        json_post(
            &format!("/{call}/decision"),
            bound(&remote, &owner, &call, "allow_for_session").await?,
        ),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, body) = send(
        remote.approvals_as(&owner),
        json_post(
            &format!("/{call}/decision"),
            json!({ "decision": { "kind": "deny" } }),
        ),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{body}");
    Ok(())
}

#[tokio::test]
async fn a_held_remote_call_records_the_tool_input_the_role_would_run() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-held-input")
        .await?
        .user_id;
    let remote = mount(&pool, true, 2)?;
    let mut log = Transcript(Vec::new());
    started(&remote, &owner, &mut log).await?;
    let call = pending_call(&remote, &owner, &mut log).await?;
    let held = ApprovalRepository::new(pool.write_pool().as_ref().clone())
        .find(&CallId::try_new(call.as_str())?)
        .await?
        .expect("the held call is recorded");
    assert_eq!(
        held.arguments,
        json!({ "command": "ls" }),
        "governance re-checks the input the engine runs, not the role's title"
    );
    Ok(())
}

#[tokio::test]
async fn a_role_whose_revocation_fails_is_left_for_the_sweep_which_keeps_its_outcome() -> Result<()>
{
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-revoke-owner")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            revoke_fails: true,
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let (status, started) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    let context_id = ContextId::try_new(started["context_id"].as_str().expect("context id"))?;
    let call_id = pending_call(&remote, &owner, &mut log).await?;
    let (status, decided) = send(
        remote.approvals_as(&owner),
        json_post(
            &format!("/{call_id}/decision"),
            bound(&remote, &owner, &call_id, "allow").await?,
        ),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::OK, "{decided}");

    let dirs = SessionDirs::under(remote.config.session_root(&context_id));
    for _ in 0..200 {
        if dirs.ended_marker().exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(dirs.ended_marker().exists(), "the recorded end is marked");
    assert!(dirs.data.exists(), "an unrevoked role keeps its data root");

    let credentials = RunCredentialService::new(
        RunCredentialRepositories::new(
            &pool,
            systemprompt_test_fixtures::oauth_fixture_repository(&pool),
        ),
        systemprompt_users::ApiKeyLifetime::unbounded(),
        systemprompt_test_fixtures::test_token_authority("https://issuer.remote-revoke.test"),
        &systemprompt_test_fixtures::test_config(),
    );
    let sessions = SessionService::new(SessionRepository::new(&pool), None);
    let mut swept = 0;
    for _ in 0..100 {
        swept = sweep_abandoned(&remote.config, &sessions, &credentials, |_leaf| Ok(false)).await?;
        if swept > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(swept, 1, "the sweep retries the revocation");
    assert!(!dirs.data.exists(), "the sweep removes the data root");
    assert!(!dirs.ended_marker().exists(), "and the marker");
    let (_, done) = send(
        remote.sessions_as(&owner),
        empty_get(&format!("/{}", context_id.as_str())),
        &mut log,
    )
    .await?;
    assert_eq!(
        done["summary"]["state"], "completed",
        "the sweep keeps the recorded outcome: {done}"
    );
    Ok(())
}

#[tokio::test]
async fn a_role_that_writes_past_its_bound_is_killed_and_its_session_fails() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-written-owner")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            writes: Some(64 * 1024),
            written_bytes: Some(1024),
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let context_id = started(&remote, &owner, &mut log).await?;
    let mut state = Value::Null;
    for _ in 0..200 {
        state = session_state(&remote, &owner, &context_id).await?;
        if !matches!(state.as_str(), Some("running" | "awaiting_approval")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        state, "failed",
        "a role past its written bound ends the session"
    );
    assert_eq!(
        remote.ends.lock().expect("ends").as_slice(),
        [RoleEnd::Kill],
        "the role is killed, not waited for"
    );
    let recorded = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM session_events WHERE context_id = $1 \
         AND event::text LIKE '%written_bytes_exceeded%'",
    )
    .bind(&context_id)
    .fetch_one(pool.write_pool().as_ref())
    .await?;
    assert_eq!(recorded, 1, "the session records why it was ended");
    Ok(())
}

#[tokio::test]
async fn a_checkout_on_a_node_with_no_cgroup_parent_is_refused_before_it_is_fetched() -> Result<()>
{
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-unconfined-owner")
        .await?
        .user_id;
    let remote = mount(&pool, true, 2)?;
    assert!(remote.config.cgroup_parent.is_none());
    let mut log = Transcript(Vec::new());
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post(
            "/remote",
            json!({
                "message_id": MessageId::generate().as_str(),
                "agent": "developer_agent",
                "prompt": "List the workspace",
                "workspace": {
                    "kind": "repository_checkout",
                    "repository": "https://example.invalid/repository.git",
                    "git_ref": "main",
                },
            }),
        ),
        &mut log,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "an unconfined checkout is refused as isolation unavailable: {body}"
    );
    assert!(
        std::fs::read_dir(&remote.config.sessions_root)
            .map_or(true, |mut dir| dir.next().is_none()),
        "nothing is left under the sessions root"
    );
    Ok(())
}

struct OffersOnly(&'static str);

#[async_trait]
impl AgentCatalog for OffersOnly {
    async fn offered_agents(
        &self,
        _user: &UserId,
    ) -> Result<Vec<AgentEntry>, Box<dyn std::error::Error + Send + Sync>> {
        let entry = serde_json::from_value(json!({
            "id": self.0,
            "name": self.0,
            "display_name": self.0,
            "description": "",
            "version": "1.0.0",
            "endpoint": "",
            "enabled": true,
            "is_default": false,
            "is_primary": false
        }))?;
        Ok(vec![entry])
    }
}

#[tokio::test]
async fn a_resume_agent_the_callers_catalogue_does_not_offer_is_refused_and_plan_is_dropped()
-> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-resume-owner")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            agents: Some(Arc::new(OffersOnly("developer_agent"))),
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let mut refused = start_body();
    refused["agent"] = json!("plan");
    refused["resume_agent"] = json!("associate_agent");
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", refused),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error_key"], AGENT_NOT_AVAILABLE, "{body}");
    assert!(remote.launches.lock().expect("launches").is_empty());
    let mut accepted = start_body();
    accepted["agent"] = json!("plan");
    accepted["resume_agent"] = json!("plan");
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", accepted),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let launches = remote.launches.lock().expect("launches");
    assert_eq!(launches.len(), 1);
    assert_eq!(
        launches[0].resume_agent, None,
        "plan as the resume agent is dropped"
    );
    Ok(())
}

#[tokio::test]
async fn an_agent_the_callers_catalogue_does_not_offer_is_refused_before_a_role_starts()
-> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "remote-unentitled-owner")
        .await?
        .user_id;
    let remote = mount_with(
        &pool,
        Mount {
            agents: Some(Arc::new(OffersOnly("associate_agent"))),
            ..Mount::default()
        },
    )?;
    let mut log = Transcript(Vec::new());
    let (status, body) = send(
        remote.sessions_as(&owner),
        json_post("/remote", start_body()),
        &mut log,
    )
    .await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error_key"], AGENT_NOT_AVAILABLE, "{body}");
    assert!(remote.launches.lock().expect("launches").is_empty());
    let (_, listed) = send(
        remote.sessions_as(&owner),
        empty_get("/?modes=remote"),
        &mut log,
    )
    .await?;
    assert_eq!(listed["sessions"], json!([]), "no session took a place");
    Ok(())
}
