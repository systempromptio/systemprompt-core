//! One launch of the confined runtime, relayed: its events out, the person's
//! controls in, and every widening approval recorded by the launcher on the
//! way through.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::io::Write;

use serde_json::Value;
use systemprompt_device::secure::Zeroizing;
use systemprompt_engine::environment::{
    ConfinedProcess, InstanceSandboxCeiling, WidenPolicyRequest,
};
use systemprompt_engine::run::Reply;
use systemprompt_engine::run::launcher::Launcher;
use systemprompt_engine::store::SessionId;
use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::engine::PermissionId;
use systemprompt_traits::{CancellationToken, OwnedTask};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;

use super::kept::Kept;
use super::{bind_widening, report};
use crate::command::control::{ControlCommand, ControlFeed};
use crate::command::event::{EventWriter, RunEvent};
use crate::command::exit::ExitStatus;
use crate::command::permission::UnusedAnswers;
use crate::command::run::RunReport;
use crate::command::runtime::RuntimeLaunch;

const RUNTIME_ERRORS: &str = "confined runtime errors";

pub(super) enum Ended {
    Relaunch { granted: usize },
    Finished(RunReport),
}

pub(super) struct Relay<'a> {
    launcher: &'a Launcher,
    context: ContextId,
    ceiling: InstanceSandboxCeiling,
    session: Option<SessionId>,
    open: bool,
    widenings: HashMap<PermissionId, WidenPolicyRequest>,
    pub(super) kept: Kept,
}

#[derive(Default)]
struct Launch {
    granted: usize,
    ending: bool,
    aborted: bool,
    // JSON: the runtime's own finished line, relayed as it was written.
    finished: Option<Value>,
}

async fn send(stdin: &mut ChildStdin, line: &str) -> bool {
    let mut bytes = line.as_bytes().to_vec();
    bytes.push(b'\n');
    stdin.write_all(&bytes).await.is_ok() && stdin.flush().await.is_ok()
}

async fn command(stdin: &mut ChildStdin, command: &ControlCommand) -> bool {
    match serde_json::to_string(command) {
        Ok(line) => send(stdin, &line).await,
        Err(error) => {
            tracing::warn!(error = %error, "a control command could not be encoded");
            false
        },
    }
}

impl<'a> Relay<'a> {
    pub(super) fn new(
        launcher: &'a Launcher,
        context: ContextId,
        ceiling: InstanceSandboxCeiling,
    ) -> Self {
        Self {
            launcher,
            context,
            ceiling,
            session: None,
            open: true,
            widenings: HashMap::new(),
            kept: Kept::default(),
        }
    }

    pub(super) const fn session(&self) -> Option<&SessionId> {
        self.session.as_ref()
    }

    pub(super) async fn follow<W: Write + Send>(
        &mut self,
        process: &mut ConfinedProcess,
        (token, launch): (&Zeroizing<String>, &RuntimeLaunch),
        (cancel, controls): (&CancellationToken, &mut ControlFeed),
        out: &mut EventWriter<W>,
    ) -> Ended {
        let child = process.child();
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Ended::Finished(report(None, self.session.clone()));
        };
        let errors = child.stderr.take().map(|stderr| {
            OwnedTask::spawn(RUNTIME_ERRORS, async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    tracing::debug!(line = %line, "confined runtime");
                }
            })
        });
        let mut state = Launch::default();
        let sent = match serde_json::to_string(launch) {
            Ok(encoded) => {
                send(&mut stdin, token.as_str()).await && send(&mut stdin, &encoded).await
            },
            Err(error) => {
                tracing::warn!(error = %error, "the runtime's launch could not be encoded");
                false
            },
        };
        if !sent {
            return Ended::Finished(report(None, self.session.clone()));
        }
        let mut lines = BufReader::new(stdout).lines();
        loop {
            tokio::select! {
                line = lines.next_line() => match line {
                    Ok(Some(line)) => {
                        self.on_line(&line, &mut state, &mut stdin, out).await;
                        if state.finished.is_some() {
                            break;
                        }
                    },
                    Ok(None) | Err(_) => break,
                },
                received = controls.recv(), if self.open => {
                    self.on_control(received, &mut state, &mut stdin).await;
                },
                () = cancel.cancelled(), if !state.aborted => {
                    state.aborted = true;
                    command(&mut stdin, &ControlCommand::Abort {}).await;
                },
            }
        }
        drop(stdin);
        drop(errors);
        if let Err(error) = process.wait().await {
            tracing::warn!(error = %error, "the confined runtime could not be waited for");
        }
        let ended = report(state.finished.as_ref(), self.session.clone());
        if state.granted > 0 && self.open && ended.status == ExitStatus::Completed {
            return Ended::Relaunch {
                granted: state.granted,
            };
        }
        let relayed = match &state.finished {
            Some(finished) => out.emit_relayed(finished),
            None => out.emit(&RunEvent::Finished {
                session_id: ended.session_id.clone(),
                outcome: ended.status,
                exit_code: ended.status.code(),
                message: ended.message.clone(),
                unused_answers: UnusedAnswers::default(),
            }),
        };
        if let Err(error) = relayed {
            tracing::warn!(error = %error, "the run's finished line could not be written");
        }
        Ended::Finished(ended)
    }

    async fn on_line<W: Write>(
        &mut self,
        line: &str,
        state: &mut Launch,
        stdin: &mut ChildStdin,
        out: &mut EventWriter<W>,
    ) {
        let Ok(mut value) = serde_json::from_str::<Value>(line) else {
            return;
        };
        if self.kept.take(&value) && !out.records_changes() {
            return;
        }
        match value.get("type").and_then(Value::as_str) {
            Some("finished") => {
                state.finished = Some(value);
                return;
            },
            Some("started") => self.started(&value),
            Some("permission_asked") => self.asked(&mut value),
            Some("status") if state.granted > 0 && !state.ending && self.idle(&value) => {
                state.ending = true;
                command(stdin, &ControlCommand::End {}).await;
            },
            _ => {},
        }
        if let Err(error) = out.emit_relayed(&value) {
            tracing::warn!(error = %error, "a runtime line could not be relayed");
        }
    }

    // JSON: a `started` line of the runtime's event stream.
    fn started(&mut self, value: &Value) {
        let Some(id) = value.get("session_id").and_then(Value::as_str) else {
            return;
        };
        let Ok(id) = SessionId::parse(id) else {
            return;
        };
        if let Err(error) = self.launcher.set_session(&self.context, &id) {
            tracing::warn!(error = %error, "the launcher could not note its session");
        }
        self.session = Some(id);
    }

    // JSON: a `permission_asked` line of the runtime's event stream, shown
    // as the launcher renders it from the request it would record.
    fn asked(&mut self, value: &mut Value) {
        if let Some((id, request)) = bind_widening(&self.context, value) {
            self.widenings.insert(id, request);
        }
    }

    // JSON: a `status` line of the runtime's event stream.
    fn idle(&self, value: &Value) -> bool {
        let root = value.get("session_id").and_then(Value::as_str);
        let status = value.pointer("/status/type").and_then(Value::as_str);
        status == Some("idle")
            && root.is_some()
            && root == self.session.as_ref().map(SessionId::as_str)
    }

    async fn on_control(
        &mut self,
        received: Option<Result<ControlCommand, crate::command::control::ControlError>>,
        state: &mut Launch,
        stdin: &mut ChildStdin,
    ) {
        let next = match received {
            Some(Ok(ControlCommand::Reply {
                id,
                reply,
                input_hash,
            })) => {
                let reply = self.approve(&id, reply, state);
                ControlCommand::Reply {
                    id,
                    reply,
                    input_hash,
                }
            },
            Some(Ok(other)) => other,
            Some(Err(error)) => {
                tracing::warn!(error = %error, "the control stream stopped");
                ControlCommand::End {}
            },
            None => ControlCommand::End {},
        };
        if matches!(next, ControlCommand::End {}) {
            self.open = false;
        }
        command(stdin, &next).await;
    }

    // Why: The only place a widening is recorded: the person's reply to a
    // widening ask this launch raised, approving it, checked by the launcher
    // against the current ceiling. A refused one reaches the runtime as a
    // rejection naming why.
    fn approve(&mut self, id: &PermissionId, reply: Reply, state: &mut Launch) -> Reply {
        let Some(request) = self.widenings.remove(id) else {
            return reply;
        };
        if !matches!(reply, Reply::Once | Reply::Always) {
            return reply;
        }
        match self.launcher.grant(&self.context, request, &self.ceiling) {
            Ok(_) => {
                state.granted += 1;
                reply
            },
            Err(refused) => Reply::Reject {
                feedback: Some(refused.to_string()),
            },
        }
    }
}
