//! The pump of one running `Remote` session: the role's lines into the
//! session record, and the session's control into the role.
//!
//! Every AG-UI event the role writes is appended after the last recorded
//! one, except an event only the instance writes (a reserved custom name or
//! a snapshot), which is dropped. A role line is at most `MAX_LINE` bytes
//! and its whole output at most `MAX_OUTPUT`; past either the session
//! fails. A held call becomes a pending governance approval for the
//! session's owner, opened under an id no other call holds (a call id
//! already in the store is refused, never taken over), linked to this
//! session and announced by an `approval_requested` event with the owner's
//! notification, all in one transaction. A tool the
//! owner allowed for the session is answered from the live grant, re-checked
//! against governance, as the owner's own decision. The decision the
//! approval store records comes back as `Decided` and is answered to the
//! role's engine. Steering
//! and cancel pass straight through. The role's `finished` line, the end of
//! its output, the wall clock and shutdown each end the pump.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::time::Duration;

use systemprompt_governance::policy::{ApprovalRepository, NewApprovalRequest};
use systemprompt_identifiers::engine::PermissionId;
use systemprompt_identifiers::{CallId, ContextId, McpServerId, McpToolName, UserId};
use systemprompt_models::sessions::{
    ApprovalOutcome, DeviceControl, RemoteReply, RemoteRoleControl, RemoteRoleLine,
    RemoteRoleOutcome, SessionState, TurnIndex,
};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, mpsc};
use tokio_util::sync::CancellationToken;

use super::error::RemoteRunError;
use super::launcher::{RoleGuard, RoleProcess};
use super::runtime::RemoteSessions;
use super::workspace::{SessionDirs, leave_changes};
use crate::approvals::ApprovalService;
use crate::sessions::{SessionService, instance_only};
use systemprompt_models::sessions::{ApprovalDecision, WorkspaceSource};

const ENGINE_SERVER: &str = "engine";
const ASK_RULE: &str = "remote_session_ask";
const TIMED_OUT_FEEDBACK: &str = "no one answered the approval in time";
pub(crate) const PROMPT_TURN: TurnIndex = TurnIndex(1);
const MAX_LINE: usize = 1024 * 1024;
const MAX_OUTPUT: usize = 64 * 1024 * 1024;

enum Next {
    Shutdown,
    Deadline,
    Control(Option<DeviceControl>),
    Line(std::io::Result<Option<String>>),
}

pub(crate) struct Pump {
    pub(crate) context_id: ContextId,
    pub(crate) owner: UserId,
    pub(crate) sessions: SessionService,
    pub(crate) approvals: ApprovalService,
    pub(crate) store: ApprovalRepository,
    pub(crate) running: RemoteSessions,
    pub(crate) control: mpsc::UnboundedReceiver<DeviceControl>,
    pub(crate) wall_clock: Duration,
    pub(crate) approval_timeout: Duration,
    pub(crate) dirs: SessionDirs,
    pub(crate) workspace: WorkspaceSource,
    pub(crate) slot: OwnedSemaphorePermit,
}

struct Streams {
    output: Box<dyn AsyncBufRead + Send + Unpin>,
    partial: Vec<u8>,
    read: usize,
    input: Box<dyn AsyncWrite + Send + Unpin>,
    held: HashMap<CallId, PermissionId>,
}

fn oversized(what: &str) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("the role's {what} is over its limit"),
    )
}

impl Streams {
    async fn next_line(&mut self) -> std::io::Result<Option<String>> {
        loop {
            let available = self.output.fill_buf().await?;
            if available.is_empty() {
                if self.partial.is_empty() {
                    return Ok(None);
                }
                let rest = std::mem::take(&mut self.partial);
                return String::from_utf8(rest)
                    .map(Some)
                    .map_err(std::io::Error::other);
            }
            let newline = available.iter().position(|byte| *byte == b'\n');
            let used = newline.map_or(available.len(), |at| at + 1);
            if self.partial.len() + used > MAX_LINE {
                return Err(oversized("line"));
            }
            self.read += used;
            if self.read > MAX_OUTPUT {
                return Err(oversized("output"));
            }
            self.partial.extend_from_slice(&available[..used]);
            self.output.consume(used);
            if newline.is_some() {
                let mut line = std::mem::take(&mut self.partial);
                line.pop();
                return String::from_utf8(line)
                    .map(Some)
                    .map_err(std::io::Error::other);
            }
        }
    }
}

const fn state_of(outcome: RemoteRoleOutcome) -> SessionState {
    match outcome {
        RemoteRoleOutcome::Completed => SessionState::Completed,
        RemoteRoleOutcome::Aborted => SessionState::Cancelled,
        RemoteRoleOutcome::Failed | RemoteRoleOutcome::Refused | RemoteRoleOutcome::TimedOut => {
            SessionState::Failed
        },
    }
}

fn reply_of(outcome: &ApprovalOutcome) -> RemoteReply {
    match outcome {
        ApprovalOutcome::Allowed => RemoteReply::Once,
        ApprovalOutcome::AllowedForSession => RemoteReply::Always,
        ApprovalOutcome::Denied { feedback } => RemoteReply::Reject {
            feedback: feedback.clone(),
        },
        ApprovalOutcome::TimedOut => RemoteReply::Reject {
            feedback: Some(TIMED_OUT_FEEDBACK.to_owned()),
        },
    }
}

async fn send(
    input: &mut (dyn AsyncWrite + Send + Unpin),
    control: &RemoteRoleControl,
) -> Result<(), RemoteRunError> {
    let mut line = serde_json::to_vec(control)?;
    line.push(b'\n');
    input.write_all(&line).await?;
    input.flush().await?;
    Ok(())
}

impl Pump {
    pub(crate) async fn run(mut self, process: RoleProcess, cancel: CancellationToken) {
        let RoleProcess {
            output,
            input,
            guard,
        } = process;
        let mut streams = Streams {
            output,
            partial: Vec::new(),
            read: 0,
            input,
            held: HashMap::new(),
        };
        let outcome = match self.drive(&mut streams, &cancel).await {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::warn!(context_id = %self.context_id, %error, "remote session pump failed");
                RemoteRoleOutcome::Failed
            },
        };
        self.finish(outcome, streams, guard).await;
    }

    async fn finish(self, outcome: RemoteRoleOutcome, streams: Streams, guard: Box<dyn RoleGuard>) {
        self.running.unregister(&self.context_id);
        drop(streams);
        guard.finish().await;
        leave_changes(&self.dirs, &self.workspace).await;
        if let Err(error) = self
            .sessions
            .update_state(&self.context_id, state_of(outcome))
            .await
        {
            tracing::warn!(context_id = %self.context_id, %error, "remote session end not recorded");
        }
        tracing::info!(context_id = %self.context_id, ?outcome, "remote session ended");
        drop(self.slot);
    }

    async fn drive(
        &mut self,
        streams: &mut Streams,
        cancel: &CancellationToken,
    ) -> Result<RemoteRoleOutcome, RemoteRunError> {
        let deadline = tokio::time::sleep(self.wall_clock);
        tokio::pin!(deadline);
        loop {
            let next = tokio::select! {
                () = cancel.cancelled() => Next::Shutdown,
                () = &mut deadline => Next::Deadline,
                command = self.control.recv() => Next::Control(command),
                line = streams.next_line() => Next::Line(line),
            };
            match next {
                Next::Shutdown => {
                    send(streams.input.as_mut(), &RemoteRoleControl::Abort {}).await?;
                    return Ok(RemoteRoleOutcome::Aborted);
                },
                Next::Deadline => {
                    send(streams.input.as_mut(), &RemoteRoleControl::Abort {}).await?;
                    return Ok(RemoteRoleOutcome::TimedOut);
                },
                Next::Control(None) => {},
                Next::Control(Some(command)) => self.apply(streams, command).await?,
                Next::Line(line) => match line? {
                    None => return Ok(RemoteRoleOutcome::Failed),
                    Some(text) => {
                        if let Some(outcome) = self.take(streams, &text).await? {
                            return Ok(outcome);
                        }
                    },
                },
            }
        }
    }

    async fn apply(
        &self,
        streams: &mut Streams,
        command: DeviceControl,
    ) -> Result<(), RemoteRunError> {
        let control = match command {
            DeviceControl::Steer { text } => RemoteRoleControl::Steer { text },
            DeviceControl::Cancel => RemoteRoleControl::Abort {},
            DeviceControl::Decided(decision) => {
                let Some(id) = streams.held.remove(decision.call_id()) else {
                    tracing::debug!(call_id = %decision.call_id(), "decision for a call the role no longer holds");
                    return Ok(());
                };
                RemoteRoleControl::Reply {
                    id,
                    reply: reply_of(decision.outcome()),
                }
            },
        };
        send(streams.input.as_mut(), &control).await
    }

    async fn take(
        &self,
        streams: &mut Streams,
        text: &str,
    ) -> Result<Option<RemoteRoleOutcome>, RemoteRunError> {
        let line: RemoteRoleLine = match serde_json::from_str(text) {
            Ok(line) => line,
            Err(error) => {
                tracing::warn!(context_id = %self.context_id, %error, "undecodable remote role line skipped");
                return Ok(None);
            },
        };
        match line {
            RemoteRoleLine::Event { event } => {
                if instance_only(&event) {
                    tracing::warn!(context_id = %self.context_id, event_type = ?event.event_type(), "a reserved event from the remote role was dropped");
                    return Ok(None);
                }
                self.sessions
                    .append_next(&self.context_id, PROMPT_TURN, vec![event])
                    .await?;
                Ok(None)
            },
            RemoteRoleLine::ApprovalAsked {
                call_id,
                permission_id,
                tool,
                title,
            } => {
                if streams.held.contains_key(&call_id) {
                    tracing::warn!(context_id = %self.context_id, %call_id, "the remote role asked twice for one call");
                    return Ok(None);
                }
                streams.held.insert(call_id.clone(), permission_id);
                if let Err(error) = self.hold(&call_id, &tool, &title).await {
                    streams.held.remove(&call_id);
                    return Err(error);
                }
                Ok(None)
            },
            RemoteRoleLine::Refused { reason } => {
                tracing::warn!(context_id = %self.context_id, ?reason, "the remote role refused to run unconfined");
                Ok(Some(RemoteRoleOutcome::Refused))
            },
            RemoteRoleLine::Finished { outcome, message } => {
                tracing::debug!(context_id = %self.context_id, ?outcome, ?message, "remote role finished");
                Ok(Some(outcome))
            },
        }
    }

    async fn hold(&self, call_id: &CallId, tool: &str, title: &str) -> Result<(), RemoteRunError> {
        let arguments = serde_json::json!({ "title": title });
        let opened = self
            .store
            .open_unique(&NewApprovalRequest {
                call_id,
                tool_name: &McpToolName::try_new(tool)?,
                server_name: &McpServerId::try_new(ENGINE_SERVER)?,
                arguments: &arguments,
                requested_by: &self.owner,
                session_id: None,
                trace_id: None,
                rule: ASK_RULE,
                expires_in_seconds: self.approval_timeout.as_secs(),
            })
            .await?;
        self.approvals
            .record_requested(&self.context_id, call_id, None)
            .await?;
        if self
            .approvals
            .granted(&self.context_id, &self.owner, &opened)
            .await?
        {
            self.approvals
                .decide(&self.owner, call_id, &ApprovalDecision::AllowForSession)
                .await?;
        }
        Ok(())
    }
}
