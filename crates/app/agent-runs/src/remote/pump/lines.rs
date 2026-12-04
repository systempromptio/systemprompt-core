//! What the pump does with one line the role wrote: an AG-UI event is
//! appended unless only the instance writes it, a held call is opened as a
//! pending approval for the session's owner (with the managed MCP server and
//! tool it would run, when the role named them: the held call is then named
//! by its governed name, the one the owner is shown and the MCP proxy
//! evaluates, not by the name the role's engine gave it), and a refusal or the
//! `finished` line ends the pump.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::NewApprovalRequest;
use systemprompt_identifiers::{CallId, McpServerId, McpToolName};
use systemprompt_models::sessions::{
    ApprovalDecision, HeldTarget, RemoteRoleLine, RemoteRoleOutcome,
};

use super::streams::Streams;
use super::{PROMPT_TURN, Pump};
use crate::remote::error::RemoteRunError;
use crate::remote::grants::SessionGrants;
use crate::sessions::instance_only;

const ENGINE_SERVER: &str = "engine";
const ASK_RULE: &str = "remote_session_ask";

struct Asked<'a> {
    call_id: &'a CallId,
    tool: &'a str,
    // JSON: the remote role's tool input, held verbatim for the engine to run.
    arguments: &'a serde_json::Value,
    target: Option<&'a HeldTarget>,
}

impl Pump {
    pub(super) async fn take(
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
                target,
            } => {
                if streams.held.contains_key(&call_id) {
                    tracing::warn!(context_id = %self.context_id, %call_id, "the remote role asked twice for one call");
                    return Ok(None);
                }
                streams.held.insert(call_id.clone(), permission_id);
                let asked = Asked {
                    call_id: &call_id,
                    tool: &tool,
                    arguments: &input,
                    target: target.as_ref(),
                };
                if let Err(error) = self.hold(asked).await {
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
            .granted(&self.context_id, &self.owner, &opened)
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
