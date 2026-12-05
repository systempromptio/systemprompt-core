//! [`ChatSendFault`]: why the last send did not go through, with a typed
//! variant for each refusal of a `Remote` session the app acts on.
//!
//! Those refusals are the caller's or the node's session cap (`429`, with
//! the count the instance reports; a cap refusal without one stays a generic
//! refusal), a command that needs a running role (`409`), and a message that
//! reached a node other than the one keeping the session (`503`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::{LimitRefusal, ProtocolFailure, Refusal};
use systemprompt_harness::client::chat::SendFault;
use systemprompt_harness::client::core::Fault;
use systemprompt_models::sessions::{
    REMOTE_NODE_AT_LIMIT, REMOTE_NOT_RUNNING, REMOTE_OTHER_NODE, REMOTE_USER_AT_LIMIT,
};

use crate::features::{self, FeatureFault};

/// Why the last send did not go through: refused before anything was sent,
/// refused by a `Remote` session's state or caps, or the run it started
/// ended in an error.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChatSendFault {
    Empty,
    AttachmentsUploading,
    AttachmentsRefused,
    AttachmentsAfterStart,
    RemoteUserAtLimit { active: u64, limit: u32 },
    RemoteNodeAtLimit { limit: u32 },
    RemoteNotRunning,
    RemoteOtherNode,
    Refused { fault: FeatureFault },
    RunFailed { message: String },
}

impl From<&SendFault> for ChatSendFault {
    fn from(fault: &SendFault) -> Self {
        match fault {
            SendFault::Empty => Self::Empty,
            SendFault::AttachmentsUploading => Self::AttachmentsUploading,
            SendFault::AttachmentsRefused => Self::AttachmentsRefused,
            SendFault::AttachmentsAfterStart => Self::AttachmentsAfterStart,
            SendFault::Refused(refused) => remote(refused).unwrap_or_else(|| Self::Refused {
                fault: features::fault(refused),
            }),
            SendFault::RunFailed { message } => Self::RunFailed {
                message: message.clone(),
            },
        }
    }
}

fn remote(fault: &Fault) -> Option<ChatSendFault> {
    let (Fault::Limit(LimitRefusal::Instance(refusal))
    | Fault::Protocol(ProtocolFailure::UnexpectedStatus(refusal))) = fault
    else {
        return None;
    };
    let Refusal {
        status,
        error_key,
        at_limit,
    } = refusal;
    match (*status, error_key.as_deref()?) {
        (429, REMOTE_USER_AT_LIMIT) => at_limit.map(|count| ChatSendFault::RemoteUserAtLimit {
            active: count.held,
            limit: count.limit,
        }),
        (429, REMOTE_NODE_AT_LIMIT) => {
            at_limit.map(|count| ChatSendFault::RemoteNodeAtLimit { limit: count.limit })
        },
        (409, REMOTE_NOT_RUNNING) => Some(ChatSendFault::RemoteNotRunning),
        (503, REMOTE_OTHER_NODE) => Some(ChatSendFault::RemoteOtherNode),
        _ => None,
    }
}
