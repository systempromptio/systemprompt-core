//! The pump of one running `Remote` session: the role's lines into the
//! session record, and the session's control into the role.
//!
//! Every AG-UI event the role writes is appended after the last recorded one,
//! except an event only the instance writes (a reserved custom name or a
//! snapshot), which is dropped. A role line is at most `MAX_LINE` bytes and its
//! whole output at most `MAX_OUTPUT`; past either the session fails. A held
//! call becomes a pending governance approval for the session's owner, opened
//! under an id no other call holds (a call id already in the store is refused,
//! never taken over), linked to this session and announced by an
//! `approval_requested` event with the owner's notification, all in one
//! transaction. A tool the owner allowed for the session is answered from the
//! live grant, re-checked against governance, as the owner's own decision. The
//! decision the approval store records comes back as `Decided` and is answered
//! to the role's engine. Steering and cancel pass straight through. The role's
//! `finished` line, the end of its output, the wall clock and shutdown each end
//! the pump; a role whose credentials were not revoked keeps its data root for
//! the start-up sweep. A role that failed, refused its sandbox or ran out of
//! time leaves a `RUN_ERROR` naming how, so the session's log says why it
//! stopped.
//!
//! What the role writes is bounded: every `WRITTEN_POLL` the pump measures the
//! workspace and the data root together, and past the session's `written_bytes`
//! (or when they cannot be measured) it ends the session itself: the role's
//! process tree is killed at once (`RoleEnd::Kill`), a `RUN_ERROR` event naming
//! the bound is appended, and the session is recorded `Failed`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::time::Duration;

use systemprompt_governance::policy::{ApprovalRepository, NewApprovalRequest};
use systemprompt_identifiers::{CallId, ContextId, McpServerId, McpToolName, UserId};
use systemprompt_models::sessions::{
    DeviceControl, RemoteReply, RemoteRoleControl, RemoteRoleLine, RemoteRoleOutcome, ResourceRef,
    TurnIndex,
};
use tokio::sync::{OwnedSemaphorePermit, mpsc};
use tokio_util::sync::CancellationToken;

mod control;
mod ending;
mod streams;
use control::{reply_of, send};
use ending::{Ending, past_written_bound};
use streams::Streams;

use super::error::RemoteRunError;
use super::launcher::{RoleGuard, RoleProcess};
use super::owner::SessionOwner;
use super::runtime::RemoteSessions;
use super::workspace::{SessionDirs, leave_changes, retain_for_sweep};
use crate::approvals::ApprovalService;
use crate::sessions::{SessionService, instance_only};
use systemprompt_models::sessions::{ApprovalDecision, WorkspaceSource};

const ENGINE_SERVER: &str = "engine";
const ASK_RULE: &str = "remote_session_ask";
const WRITTEN_POLL: Duration = Duration::from_secs(1);
pub(crate) const PROMPT_TURN: TurnIndex = TurnIndex(1);

enum Next {
    Shutdown,
    Deadline,
    Measure,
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
    pub(crate) written_bytes: u64,
    pub(crate) dirs: SessionDirs,
    pub(crate) workspace: WorkspaceSource,
    pub(crate) slot: OwnedSemaphorePermit,
    pub(crate) held: SessionOwner,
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
                Ending::Role(RemoteRoleOutcome::Failed)
            },
        };
        self.finish(outcome, streams, guard).await;
    }

    async fn finish(self, outcome: Ending, streams: Streams, guard: Box<dyn RoleGuard>) {
        self.running.unregister(&self.context_id);
        drop(streams);
        let revoked = guard.finish(outcome.role_end()).await;
        leave_changes(&self.dirs, &self.workspace, revoked.is_ok()).await;
        if let Some(event) = outcome.record(self.written_bytes)
            && let Err(error) = self
                .sessions
                .append_next(&self.context_id, PROMPT_TURN, vec![event])
                .await
        {
            tracing::warn!(context_id = %self.context_id, %error, "why the pump ended a remote session was not recorded");
        }
        let recorded = self
            .sessions
            .update_state(&self.context_id, outcome.state())
            .await;
        if let Err(error) = &recorded {
            tracing::warn!(context_id = %self.context_id, %error, "remote session end not recorded");
        }
        retain_for_sweep(&self.dirs, revoked, recorded.is_ok()).await;
        drop(self.held);
        tracing::info!(context_id = %self.context_id, ?outcome, "remote session ended");
        drop(self.slot);
    }

    async fn drive(
        &mut self,
        streams: &mut Streams,
        cancel: &CancellationToken,
    ) -> Result<Ending, RemoteRunError> {
        let deadline = tokio::time::sleep(self.wall_clock);
        tokio::pin!(deadline);
        let mut measure = tokio::time::interval(WRITTEN_POLL);
        measure.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let next = tokio::select! {
                () = cancel.cancelled() => Next::Shutdown,
                () = &mut deadline => Next::Deadline,
                _ = measure.tick() => Next::Measure,
                command = self.control.recv() => Next::Control(command),
                line = streams.next_line() => Next::Line(line),
            };
            match next {
                Next::Shutdown => {
                    send(streams.input.as_mut(), &RemoteRoleControl::Abort {}).await?;
                    return Ok(Ending::Role(RemoteRoleOutcome::Aborted));
                },
                Next::Deadline => {
                    send(streams.input.as_mut(), &RemoteRoleControl::Abort {}).await?;
                    return Ok(Ending::Role(RemoteRoleOutcome::TimedOut));
                },
                Next::Measure => {
                    if let Some(ending) =
                        past_written_bound(&self.context_id, &self.dirs, self.written_bytes).await
                    {
                        return Ok(ending);
                    }
                },
                Next::Control(None) => {},
                Next::Control(Some(command)) => self.apply(streams, command).await?,
                Next::Line(line) => match line? {
                    None => return Ok(Ending::Role(RemoteRoleOutcome::Failed)),
                    Some(text) => {
                        if let Some(outcome) = self.take(streams, &text).await? {
                            return Ok(Ending::Role(outcome));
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
            DeviceControl::Steer { text, context } => RemoteRoleControl::Steer {
                text: ResourceRef::fold_into(&text, &context),
            },
            DeviceControl::Cancel => RemoteRoleControl::Abort {},
            DeviceControl::Answer {
                question_id,
                answers,
            } => RemoteRoleControl::Answer {
                id: question_id,
                answers,
            },
            DeviceControl::Desk {
                request_id,
                decision,
                text,
            } => RemoteRoleControl::Desk {
                id: request_id,
                decision,
                text,
            },
            DeviceControl::Permit {
                permission_id,
                reply,
            } => {
                if !matches!(reply, RemoteReply::Reject { .. }) {
                    tracing::warn!(context_id = %self.context_id, permission = %permission_id, "an allow is recorded only through the approval route; refused");
                    return Ok(());
                }
                RemoteRoleControl::Reply {
                    id: permission_id,
                    reply,
                    input_hash: None,
                }
            },
            DeviceControl::Decided(decision) => {
                let Some(id) = streams.held.remove(decision.call_id()) else {
                    tracing::debug!(call_id = %decision.call_id(), "decision for a call the role no longer holds");
                    return Ok(());
                };
                RemoteRoleControl::Reply {
                    id,
                    reply: reply_of(decision.outcome()),
                    input_hash: decision.input_hash().map(str::to_owned),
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
                title: _,
                input,
            } => {
                if streams.held.contains_key(&call_id) {
                    tracing::warn!(context_id = %self.context_id, %call_id, "the remote role asked twice for one call");
                    return Ok(None);
                }
                streams.held.insert(call_id.clone(), permission_id);
                if let Err(error) = self.hold(&call_id, &tool, &input).await {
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

    async fn hold(
        &self,
        call_id: &CallId,
        tool: &str,
        // JSON: the remote role's tool input, held verbatim for the engine to run.
        arguments: &serde_json::Value,
    ) -> Result<(), RemoteRunError> {
        let opened = self
            .store
            .open_unique(&NewApprovalRequest {
                call_id,
                tool_name: &McpToolName::try_new(tool)?,
                server_name: &McpServerId::try_new(ENGINE_SERVER)?,
                arguments,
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
                .decide(
                    &self.owner,
                    call_id,
                    &ApprovalDecision::AllowForSession,
                    Some(&opened.args_digest),
                )
                .await?;
        }
        Ok(())
    }
}
