//! The `remote` role: one controlled session the instance started, run only
//! when the process is confined.
//!
//! The instance starts this role inside its sandbox for a `Remote` session.
//! Before the composition starts, the role asks the sandbox whether it is
//! confined; a process that is not is refused with a `refused` line naming
//! the reason and the `Refused` status, so a host without the sandbox never
//! runs a session permissively. A confined role signs in with the token the
//! instance wrote as the first line of its standard input, in this process
//! only (nothing is kept for a later one), then is the controlled `run`
//! with every permission request waiting for the instance's reply, its
//! events written as the session projection. It runs one turn: once that
//! turn leaves nothing waiting it writes `turn_ended` with its engine
//! session, which a relaunch re-opens with `--resume`.
//!
//! The role's session is created holding [`role_rules`]: each Drive write
//! (trash, rename, move, create, comment, propose an edit) asks, so the
//! instance holds it for the owner and the write names its held call. The
//! rules are kept with the session, so a relaunch asks the same way; a turn
//! awaiting that answer is not ended, so the role is not released under it.
//! The document routes spend the owner's allow, and are the control: a write
//! that names none is refused there.
//!
//! The sandbox lets the role reach its instance and nothing else, so its
//! `fetch` tool sends every page to the instance, which fetches it as the
//! session's user under the instance's outbound policy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Write;
use std::path::Path;

use systemprompt_engine::config::Ruleset;
use systemprompt_engine::environment::{
    EnvironmentError, EnvironmentPolicy, NetworkPolicy, ProcessLimits, ReadScope,
    SandboxEnvironment, SandboxPolicy,
};
use systemprompt_models::session::rules::{Action, Rule};
use systemprompt_models::sessions::{
    AbsolutePath, DriveWrite, ModeUnavailable, RemoteRoleLine, RemoteRoleOutcome,
};
use systemprompt_traits::CancellationToken;

use crate::command::control::ControlFeed;
use crate::command::event::EventWriter;
use crate::command::exit::ExitStatus;
use crate::command::host::HeadlessHost;
use crate::command::login::{LoginRequest, login};
use crate::command::opening::Opening;
use crate::command::role_hook::RoleHook;
use crate::command::run::{RoleRun, RunRequest, conduct};

#[must_use]
pub fn role_rules() -> Ruleset {
    DriveWrite::TOOLS
        .iter()
        .map(|tool| Rule::new(DriveWrite::PERMISSION, format!("{tool} *"), Action::Ask))
        .collect()
}

pub fn confinement(workspace: &Path) -> Result<(), ModeUnavailable> {
    let root =
        AbsolutePath::try_new(workspace).map_err(|_relative| ModeUnavailable::NoSandboxBackend)?;
    let policy = SandboxPolicy {
        writable_roots: vec![root],
        readable_roots: ReadScope::Everything,
        network: NetworkPolicy::None,
        process: ProcessLimits::default(),
        environment: EnvironmentPolicy::default(),
    };
    match SandboxEnvironment::inside(policy) {
        Ok(_) => Ok(()),
        Err(EnvironmentError::Unavailable(reason)) => Err(reason),
        Err(_other) => Err(ModeUnavailable::NoSandboxBackend),
    }
}

pub fn refuse<W: Write>(out: &mut EventWriter<W>, reason: ModeUnavailable) -> ExitStatus {
    let lines = [
        RemoteRoleLine::Refused { reason },
        RemoteRoleLine::Finished {
            outcome: RemoteRoleOutcome::Refused,
            message: Some("the remote role is not confined".to_owned()),
        },
    ];
    for line in &lines {
        if let Err(error) = out.emit_line(line) {
            tracing::warn!(%error, "the remote refusal could not be written");
        }
    }
    ExitStatus::Refused
}

pub(crate) async fn run_remote<W: Write + Send>(
    host: &HeadlessHost,
    requests: (LoginRequest, RunRequest),
    control: (&CancellationToken, ControlFeed),
    hook: Option<RoleHook>,
    out: &mut EventWriter<W>,
) -> ExitStatus {
    let (sign_in, request) = requests;
    if let Err(reason) = confinement(&request.workspace) {
        return refuse(out, reason);
    }
    let signed_in = login(host, sign_in).await;
    if !signed_in.status.is_success() {
        let finished = RemoteRoleLine::Finished {
            outcome: RemoteRoleOutcome::Failed,
            message: Some("the remote role could not sign in to the instance".to_owned()),
        };
        if let Err(error) = out.emit_line(&finished) {
            tracing::warn!(%error, "the remote sign-in failure could not be written");
        }
        return signed_in.status;
    }
    let request = RunRequest {
        release_on_idle: true,
        ..request
    };
    let opening = request
        .resume
        .clone()
        .map_or_else(|| Opening::CreateRuled(role_rules()), Opening::Reopen);
    let (cancel, controls) = control;
    let how = (true, &opening);
    Box::pin(conduct(
        host,
        &request,
        (
            cancel,
            Some(controls),
            Some(RoleRun {
                hook: hook.as_ref(),
            }),
        ),
        how,
        out,
    ))
    .await
    .status
}
