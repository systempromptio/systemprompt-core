//! One headless session through the same engine and governor as the window:
//! the `run` command.
//!
//! The composition is started, the active account's instance is awaited until
//! the sync applied it, a session is created in the workspace and each prompt
//! is admitted once the one before it left the session idle. A run stops at
//! the first prompt that does not complete. A run given a control feed then
//! stays open for its commands until the feed ends, and answers the requests
//! on the `ProposalDesk` a registered member provides. The event stream always
//! ends with a `finished` line carrying the status the process exits with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod converse;
mod patch;

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use systemprompt_engine::store::SessionId;
use systemprompt_models::session::run::{ApprovalStance, EffortLevel};
use systemprompt_models::sessions::AgentOverrideSpec;
use systemprompt_routines::proposals::ProposalDesk;
use systemprompt_traits::CancellationToken;

use crate::command::compose::Composition;
use crate::command::control::ControlFeed;
use crate::command::event::{EventWriter, RunEvent};
use crate::command::exit::ExitStatus;
use crate::command::host::HeadlessHost;
use crate::command::opening::Opening;
use crate::command::permission::{Answers, Decider, PermissionMode};
use crate::command::pump::Feeds;
use crate::command::role_hook::RoleHook;
use crate::command::stop::{Stop, describe, ready};

pub const DEFAULT_SYNC_TIMEOUT: Duration = Duration::from_secs(30);

/// One headless run, with its files already read.
///
/// `workspace` is an absolute directory. `sync_timeout` bounds the wait for
/// the instance to be applied; `timeout`, when set, bounds the whole run,
/// which is then aborted. `resume` names the engine session a remote role
/// re-opens instead of creating one, and `release_on_idle`, set only on the
/// remote role's path, ends the run with its first turn once nothing waits
/// on the person or the control feed. `effort` is the reasoning effort level
/// every prompt of the run takes; none keeps the session's, and `approval`
/// the approval stance its session takes (none keeps the session's).
/// `activate` names
/// the deferred tools its session loads from the first prompt on.
/// `agent_prompt`, with `agent` named, is the prompt that agent runs in place
/// of its own; the rest of its system prompt is unchanged. `agent_override`,
/// with `agent` named, is the owner's override of that agent (its prompt
/// winning over `agent_prompt`), applied above every settings layer.
/// `resume_agent` matters only when `agent` is the engine's `plan` agent: it
/// is the agent the session continues as once the person accepts the plan.
/// `engine_changes`, set only on a re-launched remote role, is the file its
/// launcher wrote the session's engine changes to
/// ([`crate::command::read_engine_changes`] reads it); nothing reads it yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    pub prompts: Vec<String>,
    pub workspace: PathBuf,
    pub permission_mode: PermissionMode,
    pub answers: Answers,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub resume_agent: Option<String>,
    pub effort: Option<EffortLevel>,
    pub approval: Option<ApprovalStance>,
    pub activate: Vec<String>,
    pub data_root: Option<PathBuf>,
    pub sync_timeout: Duration,
    pub timeout: Option<Duration>,
    pub resume: Option<SessionId>,
    pub release_on_idle: bool,
    pub agent_prompt: Option<String>,
    pub agent_override: Option<AgentOverrideSpec>,
    pub engine_changes: Option<PathBuf>,
}

/// How a run ended: the same status, session and message as its `finished`
/// line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub status: ExitStatus,
    pub session_id: Option<SessionId>,
    pub message: Option<String>,
}

/// What only a remote role's run carries: the hook grant its instance
/// minted for the session, when it minted one. A role's run also has its
/// `fetch` tool relay every page through the instance.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RoleRun<'a> {
    pub(crate) hook: Option<&'a RoleHook>,
}

struct Parts<'a> {
    composition: &'a Composition,
    host: &'a HeadlessHost,
    request: &'a RunRequest,
    cancel: &'a CancellationToken,
    asks_wait: bool,
    opening: &'a Opening,
}

pub async fn run<W: Write + Send>(
    host: &HeadlessHost,
    request: RunRequest,
    cancel: &CancellationToken,
    out: &mut EventWriter<W>,
) -> RunReport {
    Box::pin(conduct(
        host,
        &request,
        (cancel, None, None),
        (false, &Opening::Create),
        out,
    ))
    .await
}

pub async fn run_controlled<W: Write + Send>(
    host: &HeadlessHost,
    request: RunRequest,
    control: (&CancellationToken, ControlFeed),
    out: &mut EventWriter<W>,
) -> RunReport {
    let (cancel, controls) = control;
    let how = (false, &Opening::Create);
    Box::pin(conduct(
        host,
        &request,
        (cancel, Some(controls), None),
        how,
        out,
    ))
    .await
}

pub async fn run_replied<W: Write + Send>(
    host: &HeadlessHost,
    request: RunRequest,
    control: (&CancellationToken, ControlFeed),
    out: &mut EventWriter<W>,
) -> RunReport {
    let (cancel, controls) = control;
    let how = (true, &Opening::Create);
    Box::pin(conduct(
        host,
        &request,
        (cancel, Some(controls), None),
        how,
        out,
    ))
    .await
}

pub(crate) async fn conduct<W: Write + Send>(
    host: &HeadlessHost,
    request: &RunRequest,
    control: (&CancellationToken, Option<ControlFeed>, Option<RoleRun<'_>>),
    (asks_wait, opening): (bool, &Opening),
    out: &mut EventWriter<W>,
) -> RunReport {
    let (cancel, controls, role) = control;
    let root = host.root(request.data_root.as_deref());
    let mut decider = Decider::new(request.permission_mode, request.answers.clone());
    let report = match Composition::start(host, &root) {
        Ok(composition) => {
            if let Some(role) = role {
                composition.governance.relay_fetch_through_instance();
                if let Some(hook) = role.hook {
                    composition
                        .governance
                        .preset_hook(hook.plugin.clone(), hook.grant.clone());
                }
            }
            if let Some((agent, patch)) = patch::agent_patch(request) {
                composition.engine.override_agent(agent, patch);
            }
            let parts = Parts {
                composition: &composition,
                host,
                request,
                cancel,
                asks_wait,
                opening,
            };
            let report = Box::pin(drive(&parts, controls, &mut decider, out)).await;
            composition.shutdown().await;
            report
        },
        Err(error) => Stop::new(ExitStatus::Internal, describe(&error)).report(None),
    };
    let finished = RunEvent::Finished {
        session_id: report.session_id.clone(),
        outcome: report.status,
        exit_code: report.status.code(),
        message: report.message.clone(),
        unused_answers: decider.unused(),
    };
    if let Err(error) = out.emit(&finished) {
        tracing::warn!(error = %error, "the finished line could not be written");
    }
    report
}

async fn drive<W: Write + Send>(
    parts: &Parts<'_>,
    controls: Option<ControlFeed>,
    decider: &mut Decider,
    out: &mut EventWriter<W>,
) -> RunReport {
    if let Err(stop) = ready(parts.composition, parts.request.sync_timeout, parts.cancel).await {
        return stop.report(None);
    }
    let engine = &parts.composition.engine;
    let desk = parts
        .asks_wait
        .then(|| parts.composition.resolved.find::<ProposalDesk>())
        .flatten()
        .cloned()
        .map(|desk| {
            let events = desk.subscribe();
            (desk, events)
        });
    let feeds = Feeds {
        changes: engine.store().subscribe(),
        events: engine.subscribe(),
        controls,
        desk,
    };
    let session = match parts.opening.open(engine, &parts.request.workspace).await {
        Ok(session) => session,
        Err(stop) => return stop.report(None),
    };
    let id = session.id.clone();
    let conversed = converse::converse(parts, feeds, &session, decider, out).await;
    parts.opening.close(engine, &id).await;
    match conversed {
        Ok(()) => RunReport {
            status: ExitStatus::Completed,
            session_id: Some(id),
            message: None,
        },
        Err(stop) => stop.report(Some(id)),
    }
}
