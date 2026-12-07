//! [`RemoteReply`]: a person's answer to a held call, as the role's engine
//! takes it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::approval::ApprovalOutcome;

const TIMED_OUT_FEEDBACK: &str = "no one answered the approval in time";

/// A person's answer as the role's engine takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RemoteReply {
    Once,
    Always,
    Reject {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feedback: Option<String>,
    },
}

impl RemoteReply {
    #[must_use]
    pub fn of_outcome(outcome: &ApprovalOutcome) -> Self {
        match outcome {
            ApprovalOutcome::Allowed => Self::Once,
            ApprovalOutcome::AllowedForSession => Self::Always,
            ApprovalOutcome::Denied { feedback } => Self::Reject {
                feedback: feedback.clone(),
            },
            ApprovalOutcome::TimedOut => Self::Reject {
                feedback: Some(TIMED_OUT_FEEDBACK.to_owned()),
            },
        }
    }
}
