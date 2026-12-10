//! [`control_command`]: a control the owner sent a device's session, as the
//! [`ControlCommand`] a run takes.
//!
//! A steer stays a steer and a cancel is an abort. A recorded decision
//! answers the session's held permission whose call it names: an allow
//! keeps the hash of the input it was recorded for, a deny or a timeout
//! rejects. An allow with no hash, or a decision for a call the session does
//! not hold, is no command.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::run::{PermissionAsk, Reply};
use systemprompt_engine::store::SessionId;
use systemprompt_models::sessions::{
    ApprovalOutcome, DeviceControl, RecordedDecision, RemoteReply, ResourceRef,
};

use crate::command::ControlCommand;

#[must_use]
pub fn control_command(
    control: &DeviceControl,
    session: &SessionId,
    pending: &[PermissionAsk],
) -> Option<ControlCommand> {
    match control {
        DeviceControl::Steer {
            text,
            context,
            activate,
            agent,
            resume_agent,
            ..
        } => Some(ControlCommand::Steer {
            text: ResourceRef::fold_into(text, context),
            activate: activate.clone(),
            agent: agent.clone(),
            resume_agent: resume_agent.clone(),
        }),
        DeviceControl::Cancel => Some(ControlCommand::Abort {}),
        DeviceControl::Decided(decision) => decided(decision, session, pending),
        DeviceControl::Answer {
            question_id,
            answers,
        } => Some(ControlCommand::Answer {
            id: question_id.clone(),
            answers: answers.clone(),
        }),
        DeviceControl::Desk {
            request_id,
            decision,
            text,
        } => Some(ControlCommand::Desk {
            id: request_id.clone(),
            decision: *decision,
            text: text.clone(),
        }),
        DeviceControl::Permit {
            permission_id,
            reply: RemoteReply::Reject { feedback },
        } => Some(ControlCommand::Reply {
            id: permission_id.clone(),
            reply: Reply::Reject {
                feedback: feedback.clone(),
            },
            input_hash: None,
        }),
        DeviceControl::Permit { permission_id, .. } => {
            tracing::warn!(permission = %permission_id, "an allow is recorded only through the approval route; refused");
            None
        },
    }
}

fn decided(
    decision: &RecordedDecision,
    session: &SessionId,
    pending: &[PermissionAsk],
) -> Option<ControlCommand> {
    let ask = pending.iter().find(|ask| {
        &ask.session == session && ask.call_id.as_str() == decision.call_id().as_str()
    })?;
    let reply = match decision.outcome() {
        ApprovalOutcome::Allowed => Reply::Once,
        ApprovalOutcome::AllowedForSession => Reply::Always,
        ApprovalOutcome::Denied { feedback } => Reply::Reject {
            feedback: feedback.clone(),
        },
        ApprovalOutcome::TimedOut => Reply::Reject { feedback: None },
    };
    let command = ControlCommand::Reply {
        id: ask.id.clone(),
        reply,
        input_hash: decision.input_hash().map(str::to_owned),
    };
    if command.is_unbound_allow() {
        tracing::warn!(call = %decision.call_id(), "an allow names no input hash; refused");
        return None;
    }
    Some(command)
}
