//! The confined runtime of a local `Sandboxed` session: the `runtime`
//! command its launcher starts inside the sandbox.
//!
//! Before it reads anything the process makes itself non-dumpable, so no
//! tool it starts (or any other process of the user) opens its
//! `/proc/<pid>/mem` or `environ` and takes the token or the key that
//! seals it.
//!
//! Standard input carries, in order, the instance token, the launch (one
//! JSON [`RuntimeLaunch`] line) and then the control stream; standard output
//! is the run's event stream, which the launcher reads. The token signs this
//! process in under the runtime's own data root, which the launcher keeps
//! under its data root, outside the workspace and every root the policy
//! grants; the confined tree reaches no keyring, so the token is sealed under
//! a key held only in this process's memory. The launch names the launcher's
//! statement of this process's confinement, which the engine accepts only when
//! the kernel confirms it, and the session to resume after a relaunch with
//! the file of its data root holding the session's engine changes, which the
//! runtime restores before it resumes. Every
//! permission request waits for a reply over the control stream, which only the
//! launcher writes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use systemprompt_engine::environment::sandbox;
use systemprompt_engine::run::{ProcessConfinement, SandboxSettings};
use systemprompt_engine::store::{Recorded, SessionId};
use systemprompt_traits::CancellationToken;

use crate::command::control::read_controls;
use crate::command::engine_changes::{RebuildError, handed_engine_changes, handed_recorded};
use crate::command::event::{EventWriter, RunEvent};
use crate::command::exit::ExitStatus;
use crate::command::host::HeadlessHost;
use crate::command::login::{LoginRequest, login, read_token};
use crate::command::opening::{ConfinedLaunch, Opening};
use crate::command::permission::{Answers, PermissionMode, UnusedAnswers};
use crate::command::run::{RunRequest, conduct};

/// What a launcher tells the runtime it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeLaunch {
    pub workspace: PathBuf,
    pub state: PathBuf,
    pub instance: String,
    pub confinement: ProcessConfinement,
    pub settings: SandboxSettings,
    pub session: Option<SessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_changes: Option<PathBuf>,
    pub prompts: Vec<String>,
    pub model: Option<String>,
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_agent: Option<String>,
    pub sync_timeout_secs: u64,
    pub timeout_secs: Option<u64>,
}

fn finish<W: Write>(out: &mut EventWriter<W>, status: ExitStatus, message: &str) -> ExitStatus {
    let finished = RunEvent::Finished {
        session_id: None,
        outcome: status,
        exit_code: status.code(),
        message: Some(message.to_owned()),
        unused_answers: UnusedAnswers::default(),
    };
    if let Err(error) = out.emit(&finished) {
        tracing::warn!(error = %error, "the runtime's finished line could not be written");
    }
    status
}

pub async fn run_runtime<R, W>(
    host: &HeadlessHost,
    input: R,
    cancel: &CancellationToken,
    out: &mut EventWriter<W>,
) -> ExitStatus
where
    R: BufRead + Send + 'static,
    W: Write + Send,
{
    if sandbox::forbid_inspection().is_err() {
        return finish(
            out,
            ExitStatus::Internal,
            "the runtime could not keep other processes out of its memory",
        );
    }
    let mut input = input;
    let Ok(token) = read_token(&mut input) else {
        return finish(out, ExitStatus::Usage, "the runtime read no instance token");
    };
    let mut line = String::new();
    let launch = match input.read_line(&mut line) {
        Ok(_) => serde_json::from_str::<RuntimeLaunch>(line.trim()),
        Err(error) => Err(serde_json::Error::io(error)),
    };
    let Ok(launch) = launch else {
        return finish(
            out,
            ExitStatus::Usage,
            "the runtime read no launch it could decode",
        );
    };
    let host = HeadlessHost {
        data_root: launch.state.clone(),
        home: launch.state.join("home"),
        ..host.clone()
    };
    let signed = login(
        &host,
        LoginRequest {
            instance: launch.instance.clone(),
            token,
            fingerprint: None,
            data_root: Some(launch.state.clone()),
        },
    )
    .await;
    if !signed.status.is_success() {
        return finish(
            out,
            signed.status,
            "the confined runtime could not sign in to the instance",
        );
    }
    let recorded = match handed(&launch) {
        Ok(recorded) => recorded,
        Err(reason) => {
            tracing::warn!(%reason, "a relaunched runtime's session could not be rebuilt");
            return finish(
                out,
                ExitStatus::Internal,
                "the session's state could not be rebuilt from what the launcher handed",
            );
        },
    };
    let (controls, _reader) = read_controls(input);
    let request = RunRequest {
        prompts: launch.prompts,
        workspace: launch.workspace,
        permission_mode: PermissionMode::default(),
        answers: Answers::default(),
        model: launch.model,
        agent: launch.agent,
        resume_agent: launch.resume_agent,
        effort: None,
        approval: None,
        activate: Vec::new(),
        data_root: Some(launch.state),
        sync_timeout: Duration::from_secs(launch.sync_timeout_secs),
        timeout: launch.timeout_secs.map(Duration::from_secs),
        resume: None,
        release_on_idle: false,
        agent_prompt: None,
        agent_override: None,
        engine_changes: None,
    };
    let opening = Opening::Confined(Box::new(ConfinedLaunch {
        confinement: launch.confinement,
        settings: launch.settings,
        session: launch.session,
        recorded,
    }));
    let how = (true, &opening);
    Box::pin(conduct(
        &host,
        &request,
        (cancel, Some(controls)),
        how,
        None,
        out,
    ))
    .await
    .status
}

// Why: The changes a relaunch rebuilds its session from, taken only from the
// file of its own data root; a first launch is handed none and needs none.
fn handed(launch: &RuntimeLaunch) -> Result<Vec<Recorded>, RebuildError> {
    if launch.session.is_none() {
        return Ok(Vec::new());
    }
    let path = launch
        .engine_changes
        .as_deref()
        .map(|path| handed_engine_changes(path, Some(&launch.state)))
        .transpose()
        .map_err(RebuildError::Unreadable)?;
    handed_recorded(path.as_deref())
}
