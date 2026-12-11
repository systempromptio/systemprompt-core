//! What the pump does with one line the role wrote.
//!
//! An AG-UI event is appended unless only the instance writes it, a held call
//! is opened as a pending approval for the session's owner (with the managed
//! MCP server and tool it would run, when the role named them: the held call is
//! then named by its governed name, the one the MCP proxy evaluates, and the
//! owner is shown the server and the tool as two fields), and a refusal or
//! the `finished` line ends the pump. The `turn_ended` line ends the turn
//! only while the role holds no call; it names how many steers the role
//! took, and the steers forwarded past that count go with the turn's end to
//! the next launch and are named untaken in the turn's `RUN_FINISHED`, so
//! the log reads them as waiting. A `turn_ended` line while a call is held is
//! recorded as a `RUN_ERROR` and the turn stays open: the role has returned, so
//! the end of its output ends the session.
//!
//! A `status` line is kept in the session's log as the instance's own
//! connections event (`SessionConnections`), the latest one being the
//! session's connection state; nothing else records it. A `child` line and
//! a `subtask_started` event are recorded as `children` says. What is kept is
//! capped (`SessionConnections::capped`) whatever the role sent.
//!
//! A held call naming a target the instance does not admit (`HeldTargets`:
//! a malformed name, or a server that is not one of its enabled internal MCP
//! servers) is rejected to the role at once and never held. A held call the
//! owner already allowed for the session is answered from the standing grant
//! for its exact server and tool, matched as two fields; a Drive write never
//! is, since its owner decides each write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::NewApprovalRequest;
use systemprompt_identifiers::engine::{PermissionId, SessionId as EngineSessionId};
use systemprompt_identifiers::{CallId, McpServerId, McpToolName, MessageId};
use systemprompt_models::sessions::{
    ApprovalDecision, ENGINE_SERVER, HeldTarget, RemoteReply, RemoteRoleControl, RemoteRoleLine,
    RemoteRoleOutcome, SessionConnections,
};

use super::Pump;
use super::control::send;
use super::ending::{Ending, Stop, turn_end_while_held};
use super::streams::{HeldAsk, Streams};
use super::turns::turn_finished;
use crate::remote::error::RemoteRunError;
use crate::remote::grants::SessionGrants;
use crate::sessions::instance_only;

const ASK_RULE: &str = "remote_session_ask";
const UNADMITTED_TARGET: &str = "the instance holds no call for that MCP server and tool";

struct Asked<'a> {
    call_id: &'a CallId,
    tool: &'a str,
    // JSON: the remote role's tool input, held verbatim for the engine to run.
    arguments: &'a serde_json::Value,
    target: Option<&'a HeldTarget>,
}

impl Pump {
    pub(super) async fn take(
        &mut self,
        streams: &mut Streams,
        text: &str,
    ) -> Result<Option<Stop>, RemoteRunError> {
        let line: RemoteRoleLine = match serde_json::from_str(text) {
            Ok(line) => line,
            Err(error) => {
                tracing::warn!(context_id = %self.context_id, %error, "undecodable remote role line skipped");
                return Ok(None);
            },
        };
        match line {
            RemoteRoleLine::Event { event } => {
                streams.clock.observe(&event, tokio::time::Instant::now());
                if instance_only(&event) {
                    tracing::warn!(context_id = %self.context_id, event_type = ?event.event_type(), "a reserved event from the remote role was dropped");
                    return Ok(None);
                }
                let event = self.subtask_marked(event).await?;
                self.sessions
                    .append_next(&self.context_id, self.turn, vec![event])
                    .await?;
                Ok(None)
            },
            RemoteRoleLine::Child {
                child_session,
                event,
            } => {
                self.child_event(&child_session, event).await?;
                Ok(None)
            },
            RemoteRoleLine::ApprovalAsked {
                call_id,
                permission_id,
                tool,
                title: _,
                input,
                target,
            } => {
                let asked = Asked {
                    call_id: &call_id,
                    tool: &tool,
                    arguments: &input,
                    target: target.as_ref(),
                };
                self.ask(streams, permission_id, asked).await?;
                Ok(None)
            },
            RemoteRoleLine::Refused { reason } => {
                tracing::warn!(context_id = %self.context_id, ?reason, "the remote role refused to run unconfined");
                Ok(Some(Stop::End(Ending::Role(RemoteRoleOutcome::Refused))))
            },
            RemoteRoleLine::TurnEnded { session, steers } => {
                self.turn_ended(streams.held.len(), session, steers).await
            },
            RemoteRoleLine::Finished { outcome, message } => {
                tracing::debug!(context_id = %self.context_id, ?outcome, ?message, "remote role finished");
                Ok(Some(Stop::End(Ending::Role(outcome))))
            },
            RemoteRoleLine::Status { connections } => {
                self.keep_connections(SessionConnections { connections }.capped())
                    .await?;
                Ok(None)
            },
        }
    }

    async fn keep_connections(
        &self,
        connections: SessionConnections,
    ) -> Result<(), RemoteRunError> {
        let Some(event) = connections.event() else {
            tracing::warn!(context_id = %self.context_id, "the remote role's connection status could not be encoded");
            return Ok(());
        };
        self.sessions
            .append_next(&self.context_id, self.turn, vec![event])
            .await?;
        Ok(())
    }

    async fn turn_ended(
        &mut self,
        held: usize,
        session: EngineSessionId,
        steers: u32,
    ) -> Result<Option<Stop>, RemoteRunError> {
        if held > 0 {
            tracing::warn!(context_id = %self.context_id, held, "the remote role ended its turn while holding calls; the turn stays open and the role's exit ends the session");
            self.sessions
                .append_next(&self.context_id, self.turn, vec![turn_end_while_held()])
                .await?;
            return Ok(None);
        }
        let taken = usize::try_from(steers)
            .unwrap_or(usize::MAX)
            .min(self.forwarded.len());
        let unabsorbed = self.forwarded.split_off(taken);
        let untaken: Vec<MessageId> = unabsorbed
            .iter()
            .map(|(message, _)| message.id.clone())
            .collect();
        self.sessions
            .append_next(
                &self.context_id,
                self.turn,
                vec![turn_finished(&self.context_id, self.turn, &untaken)],
            )
            .await?;
        if !unabsorbed.is_empty() {
            tracing::info!(context_id = %self.context_id, unabsorbed = unabsorbed.len(), "the remote role ended its turn before it took every steer");
        }
        Ok(Some(Stop::TurnEnded {
            session,
            unabsorbed,
        }))
    }

    async fn ask(
        &self,
        streams: &mut Streams,
        permission_id: PermissionId,
        asked: Asked<'_>,
    ) -> Result<(), RemoteRunError> {
        let call_id = asked.call_id;
        if streams.held.contains_key(call_id) {
            tracing::warn!(context_id = %self.context_id, %call_id, "the remote role asked twice for one call");
            return Ok(());
        }
        if let Some(target) = asked.target.filter(|target| !self.targets.admits(target)) {
            tracing::warn!(context_id = %self.context_id, %call_id, server = %target.server, tool = %target.tool, "the remote role asked to hold a call for a target the instance does not admit");
            let reject = RemoteRoleControl::Reply {
                id: permission_id,
                reply: RemoteReply::Reject {
                    feedback: Some(UNADMITTED_TARGET.to_owned()),
                },
                input_hash: None,
            };
            return send(streams.input.as_mut(), &reject).await;
        }
        streams.held.insert(
            call_id.clone(),
            HeldAsk {
                permission: permission_id,
            },
        );
        if let Err(error) = self.hold(asked).await {
            streams.held.remove(call_id);
            return Err(error);
        }
        Ok(())
    }

    async fn hold(&self, asked: Asked<'_>) -> Result<(), RemoteRunError> {
        let Asked {
            call_id,
            tool,
            arguments,
            target,
        } = asked;
        let opened = self
            .store
            .open_unique(&NewApprovalRequest {
                call_id,
                tool_name: &target.map_or_else(
                    || McpToolName::try_new(tool),
                    |target| Ok(target.governed_name()),
                )?,
                server_name: &McpServerId::try_new(ENGINE_SERVER)?,
                target,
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
        let SessionGrants::Checked(decider) = &self.grants else {
            return Ok(());
        };
        if decider
            .granted(&self.context_id, &self.owner, &opened, target)
            .await?
            && let Err(error) = decider
                .decide(
                    &self.owner,
                    call_id,
                    &ApprovalDecision::AllowForSession,
                    Some(&opened.args_digest),
                )
                .await
        {
            tracing::warn!(context_id = %self.context_id, %call_id, %error, "the session grant did not answer the held call; it waits for the owner");
        }
        Ok(())
    }
}
