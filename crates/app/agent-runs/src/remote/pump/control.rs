//! What the pump writes to a role: a recorded approval outcome as the role's
//! reply, and one control line on its standard input.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::sessions::{ApprovalOutcome, RemoteReply, RemoteRoleControl};
use tokio::io::{AsyncWrite, AsyncWriteExt};

use super::super::error::RemoteRunError;

const TIMED_OUT_FEEDBACK: &str = "no one answered the approval in time";

pub(super) fn reply_of(outcome: &ApprovalOutcome) -> RemoteReply {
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
