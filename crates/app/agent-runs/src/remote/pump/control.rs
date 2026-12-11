//! What the pump writes to a role: each command the session's control
//! channel carries as the role's control line (a steer recorded first as the
//! owner's message, and dropped when the log already holds its id, an allow
//! refused unless the approval route recorded it), a recorded approval outcome
//! as the role's reply, and one control line on its standard input.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::sessions::{DeviceControl, RemoteReply, RemoteRoleControl, ResourceRef};
use tokio::io::{AsyncWrite, AsyncWriteExt};

use super::super::error::RemoteRunError;
use super::Pump;
use super::streams::Streams;
use super::turns::OwnerMessage;

pub(super) async fn send(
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
    pub(super) async fn apply(
        &mut self,
        streams: &mut Streams,
        command: DeviceControl,
    ) -> Result<(), RemoteRunError> {
        let control = match command {
            DeviceControl::Steer {
                message_id,
                text,
                context,
                activate,
                agent,
                resume_agent,
            } => {
                let message = OwnerMessage {
                    id: message_id,
                    text,
                    activate,
                    agent,
                    resume_agent,
                };
                let Some(control) = self.steer(message, &context).await? else {
                    return Ok(());
                };
                control
            },
            DeviceControl::Cancel => {
                self.cancelled = true;
                RemoteRoleControl::Abort {}
            },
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
                let Some(held) = streams.held.remove(decision.call_id()) else {
                    tracing::debug!(call_id = %decision.call_id(), "decision for a call the role no longer holds");
                    return Ok(());
                };
                RemoteRoleControl::Reply {
                    id: held.permission,
                    reply: RemoteReply::of_outcome(decision.outcome()),
                    input_hash: decision.input_hash().map(str::to_owned),
                }
            },
        };
        if let Err(error) = send(streams.input.as_mut(), &control).await {
            tracing::warn!(context_id = %self.context_id, %error, "a command did not reach the remote role; its turn end or exit decides what follows");
        }
        Ok(())
    }

    async fn steer(
        &mut self,
        message: OwnerMessage,
        context: &[ResourceRef],
    ) -> Result<Option<RemoteRoleControl>, RemoteRunError> {
        if !self.record_steer(&message, context).await? {
            tracing::debug!(context_id = %self.context_id, message_id = %message.id, "a steer the log already holds is not sent again");
            return Ok(None);
        }
        Ok(Some(RemoteRoleControl::Steer {
            text: ResourceRef::fold_into(&message.text, context),
            activate: message.activate,
            agent: message.agent,
            resume_agent: message.resume_agent,
        }))
    }
}
