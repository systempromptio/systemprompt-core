//! The launcher of a local `Sandboxed` run: `run --mode sandboxed`.
//!
//! The launcher runs unconfined and holds the session's authoritative record
//! in its own store under the data root (`systemprompt_engine::run::launcher`).
//! It starts the runtime, the same program's `runtime` command, inside the
//! sandbox with the policy that record gives, and stands between it and the
//! person driving the run: the runtime's event stream is relayed out, the
//! control stream is relayed in, and the launcher is the only writer of the
//! runtime's control stream. A widening the runtime asks for is recorded by
//! the launcher when the person's reply approving it passes through, and
//! only then, after the launcher checked it against the current ceiling; a
//! widening the launcher refuses reaches the runtime as a rejection. Once
//! the session is idle after a recorded widening, the launcher ends the
//! runtime, writes a `relaunched` line and starts it again with the wider
//! policy, resuming the same session. Nothing the runtime wrote to its own
//! store decides that policy. The runtime's store is in its memory, so the
//! launcher keeps the engine changes the runtime reports and hands them to
//! the relaunch, which rebuilds the session from them and then rewrites its
//! mode and sandbox record from the launcher's statement (`kept`).
//!
//! Before anything is launched the workspace is settled (symlinks resolved)
//! and the launcher takes the repository's writer slot, so a second
//! sandboxed run over the same repository is refused rather than sharing
//! the checkout. The runtime's state lives under the launcher's data root,
//! never in the workspace, owner-only, and is removed when the run ends. A
//! widening ask is shown to the person as the
//! launcher renders it from the request it would record ([`bind_widening`]),
//! so what is approved is what is recorded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod bind;
mod kept;
mod relay;

pub use bind::bind_widening;

use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::PathBuf;

use serde_json::Value;
use systemprompt_device::secure::Zeroizing;
use systemprompt_engine::environment::{
    AbsolutePath, InstanceSandboxCeiling, NetworkDestination, ProcessSpec, ReadScope, SandboxPreset,
};
use systemprompt_engine::run::launcher::{LaunchRefused, Launcher};
use systemprompt_engine::run::{ProcessConfinement, SandboxSettings};
use systemprompt_engine::store::SessionId;
use systemprompt_identifiers::ContextId;
use systemprompt_traits::CancellationToken;

use crate::command::control::ControlFeed;
use crate::command::event::{EventWriter, RunEvent};
use crate::command::exit::ExitStatus;
use crate::command::host::HeadlessHost;
use crate::command::permission::UnusedAnswers;
use crate::command::run::{RunReport, RunRequest};
use crate::command::runtime::RuntimeLaunch;
use relay::{Ended, Relay};

const RUNTIME: &str = "runtime";

/// A sandboxed run: the run itself, the instance and token its runtime signs
/// in with, the preset its policy starts from, and the instance's ceiling.
#[derive(Clone)]
pub struct SandboxedRequest {
    pub run: RunRequest,
    pub instance: String,
    pub token: Zeroizing<String>,
    pub preset: SandboxPreset,
    pub ceiling: InstanceSandboxCeiling,
}

impl fmt::Debug for SandboxedRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SandboxedRequest")
            .field("run", &self.run)
            .field("instance", &self.instance)
            .field("preset", &self.preset)
            .field("ceiling", &self.ceiling)
            .finish_non_exhaustive()
    }
}

/// The program a launcher starts as the confined runtime, with the arguments
/// that select its `runtime` command and any variables it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeProgram {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

impl RuntimeProgram {
    // Why: This same binary, given the arguments that came before the headless
    // command's own (`trailing` of them), then `runtime`.
    pub fn this_binary(trailing: usize) -> std::io::Result<Self> {
        let program = std::env::current_exe()?.into_os_string();
        let given: Vec<OsString> = std::env::args_os().skip(1).collect();
        let prefix = given.len().saturating_sub(trailing);
        let mut args: Vec<OsString> = given.into_iter().take(prefix).collect();
        args.push(OsString::from(RUNTIME));
        Ok(Self {
            program,
            args,
            env: Vec::new(),
        })
    }
}

// Why: The ceiling of a sandboxed run from the roots a widening may write
// under; it reads anything and reaches no destination beyond the preset's.
#[must_use]
pub fn ceiling(write: &[PathBuf]) -> Option<InstanceSandboxCeiling> {
    let max_writable = write
        .iter()
        .map(|path| AbsolutePath::try_new(path.clone()).ok())
        .collect::<Option<Vec<_>>>()?;
    Some(InstanceSandboxCeiling {
        max_writable,
        max_readable: ReadScope::Everything,
        destinations: Vec::new(),
    })
}

fn destination(instance: &str) -> Option<NetworkDestination> {
    let url = url::Url::parse(instance).ok()?;
    Some(NetworkDestination {
        host: url.host_str()?.to_owned(),
        port: url.port_or_known_default()?,
    })
}

fn refused<W: Write>(out: &mut EventWriter<W>, status: ExitStatus, message: String) -> RunReport {
    let finished = RunEvent::Finished {
        session_id: None,
        outcome: status,
        exit_code: status.code(),
        message: Some(message.clone()),
        unused_answers: UnusedAnswers::default(),
    };
    if let Err(error) = out.emit(&finished) {
        tracing::warn!(error = %error, "the launcher's finished line could not be written");
    }
    RunReport {
        status,
        session_id: None,
        message: Some(message),
    }
}

pub async fn run_sandboxed<W: Write + Send>(
    host: &HeadlessHost,
    request: SandboxedRequest,
    program: &RuntimeProgram,
    control: (&CancellationToken, ControlFeed),
    out: &mut EventWriter<W>,
) -> RunReport {
    let (cancel, mut controls) = control;
    let root = host.root(request.run.data_root.as_deref());
    let Some(instance) = destination(&request.instance) else {
        let message = format!("{} names no host and port", request.instance);
        return refused(out, ExitStatus::Usage, message);
    };
    let settings = SandboxSettings {
        preset: request.preset,
        instance,
        ceiling: request.ceiling.clone(),
    };
    let opened = Launcher::settle_workspace(&request.run.workspace).and_then(|workspace| {
        let launcher = Launcher::open(&root.root)?;
        let slot = launcher.take_writer(&workspace)?;
        let launch = launcher.begin(&workspace, &settings)?;
        Ok((launcher, launch, slot, workspace))
    });
    let (launcher, launch, _slot, workspace) = match opened {
        Ok(opened) => opened,
        Err(error) => return refused(out, ExitStatus::Refused, error.to_string()),
    };
    let context = launch.context_id.clone();
    let mut relay = Relay::new(&launcher, context.clone(), settings.ceiling.clone());
    let mut prompts = request.run.prompts.clone();
    let spec = ProcessSpec {
        program: program.program.clone(),
        args: program.args.clone(),
        cwd: workspace.clone(),
        env: program.env.clone(),
    };
    loop {
        let confinement = match launcher.confinement(&context, &workspace, &settings) {
            Ok(confinement) => confinement,
            Err(error) => return failed(out, (&launcher, &context), ExitStatus::Refused, &error),
        };
        let state = launcher.state(&context);
        let handed = relay.session().and_then(|_| relay.kept.handed(&state));
        let runtime = runtime_launch(
            &request,
            (workspace.clone(), state, handed),
            (confinement.clone(), settings.clone()),
            (relay.session().cloned(), std::mem::take(&mut prompts)),
        );
        let mut process = match launcher.launch(&confinement, &spec) {
            Ok(process) => process,
            Err(error) => {
                return failed(out, (&launcher, &context), ExitStatus::Unavailable, &error);
            },
        };
        match relay
            .follow(
                &mut process,
                (&request.token, &runtime),
                (cancel, &mut controls),
                out,
            )
            .await
        {
            Ended::Relaunch { granted } => {
                let line = RunEvent::Relaunched {
                    session_id: relay.session().cloned(),
                    granted,
                };
                if let Err(error) = out.emit(&line) {
                    tracing::warn!(error = %error, "the relaunched line could not be written");
                }
            },
            Ended::Finished(report) => return ended(&launcher, &context, report),
        }
    }
}

// Why: The launch line the runtime of `request` reads at each start.
fn runtime_launch(
    request: &SandboxedRequest,
    (workspace, state, engine_changes): (PathBuf, PathBuf, Option<PathBuf>),
    (confinement, settings): (ProcessConfinement, SandboxSettings),
    (session, prompts): (Option<SessionId>, Vec<String>),
) -> RuntimeLaunch {
    RuntimeLaunch {
        workspace,
        state,
        instance: request.instance.clone(),
        confinement,
        settings,
        session,
        engine_changes,
        prompts,
        model: request.run.model.clone(),
        agent: request.run.agent.clone(),
        resume_agent: request.run.resume_agent.clone(),
        sync_timeout_secs: request.run.sync_timeout.as_secs().max(1),
        timeout_secs: request.run.timeout.map(|limit| limit.as_secs().max(1)),
    }
}

fn failed<W: Write>(
    out: &mut EventWriter<W>,
    (launcher, context): (&Launcher, &ContextId),
    status: ExitStatus,
    error: &LaunchRefused,
) -> RunReport {
    let report = refused(out, status, error.to_string());
    ended(launcher, context, report)
}

// Why: A run has ended: its runtime's state (sealed token, transcript store,
// HOME) is removed; only the launcher's record stays.
fn ended(launcher: &Launcher, context: &ContextId, report: RunReport) -> RunReport {
    if let Err(error) = launcher.end(context) {
        tracing::warn!(error = %error, "the ended runtime's state was not removed");
    }
    report
}

// JSON: the runtime's finished line, read for its exit code and message.
pub(super) fn report(finished: Option<&Value>, session: Option<SessionId>) -> RunReport {
    let Some(finished) = finished else {
        return RunReport {
            status: ExitStatus::Internal,
            session_id: session,
            message: Some("the confined runtime ended without finishing".to_owned()),
        };
    };
    let status = finished
        .get("exit_code")
        .and_then(Value::as_u64)
        .and_then(|code| u8::try_from(code).ok())
        .and_then(ExitStatus::of_code)
        .unwrap_or(ExitStatus::Internal);
    RunReport {
        status,
        session_id: session,
        message: finished
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}
