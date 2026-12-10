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
//! A relaunch starts on an empty store: before the composition starts it
//! reads the changes its launcher handed it (`--engine-changes-file`), from
//! the session's latest baseline on, and the session is rebuilt from them
//! before it is re-opened. Changes that are absent, unreadable, undecodable
//! or hold no baseline end the role with a `Failed` `finished` line saying
//! the session's state could not be rebuilt. Rebuilt from more than
//! [`RESTATE_AFTER`] changes, the role restates its baseline after
//! `started`, so the next relaunch reads from it rather than over the
//! instance's cap.
//!
//! The role's session is created holding [`role_rules`]: each Drive write
//! (trash, rename, move, create, comment, propose an edit) asks, so the
//! instance holds it for the owner and the write names its held call. The
//! rules are kept with the session, so a relaunch asks the same way; a turn
//! awaiting that answer is not ended, so the role is not released under it.
//! The document routes spend the owner's allow, and are the control: a write
//! that names none is refused there.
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
use crate::command::engine_changes::{RebuildError, handed_recorded};
use crate::command::event::EventWriter;
use crate::command::exit::ExitStatus;
use crate::command::host::HeadlessHost;
use crate::command::login::{LoginRequest, login};
use crate::command::opening::{Opening, Reopening};
use crate::command::role_hook::RoleHook;
use crate::command::run::{RunRequest, conduct};

pub const RESTATE_AFTER: usize = 2_000;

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

pub async fn run_remote<W: Write + Send>(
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
        failed(out, "the remote role could not sign in to the instance");
        return signed_in.status;
    }
    let request = RunRequest {
        release_on_idle: true,
        ..request
    };
    let opening = match opening(&request) {
        Ok(opening) => opening,
        Err(reason) => {
            tracing::warn!(%reason, "a resumed remote session could not be rebuilt");
            failed(
                out,
                "the session's state could not be rebuilt from its record",
            );
            return ExitStatus::Internal;
        },
    };
    let (cancel, controls) = control;
    let how = (true, &opening);
    Box::pin(conduct(
        host,
        &request,
        (cancel, Some(controls)),
        how,
        hook.as_ref(),
        out,
    ))
    .await
    .status
}

fn opening(request: &RunRequest) -> Result<Opening, RebuildError> {
    let Some(session) = request.resume.clone() else {
        return Ok(Opening::CreateRuled(role_rules()));
    };
    let recorded = handed_recorded(request.engine_changes.as_deref())?;
    Ok(Opening::Reopen(Box::new(Reopening {
        session,
        restates: recorded.len() > RESTATE_AFTER,
        recorded,
    })))
}

fn failed<W: Write>(out: &mut EventWriter<W>, message: &str) {
    let finished = RemoteRoleLine::Finished {
        outcome: RemoteRoleOutcome::Failed,
        message: Some(message.to_owned()),
    };
    if let Err(error) = out.emit_line(&finished) {
        tracing::warn!(%error, "the remote role's failure could not be written");
    }
}
