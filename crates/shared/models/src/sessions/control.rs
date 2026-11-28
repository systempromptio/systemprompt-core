//! The control downlink: what other clients may send a running session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{CallId, ContextId, DeviceId, UserId};

/// A command for a running session: low-volume control, never tool
/// execution. For a local session it is queued to the one device running
/// it; for a `Remote` session the instance applies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ControlCommand {
    /// Allow the held call. Decided on the instance first (see
    /// [`super::ApprovalDecisionResponse`]); the device receives only the
    /// recorded outcome.
    Approve { call_id: CallId },
    /// Deny the held call; `feedback` is returned to the agent.
    Deny {
        call_id: CallId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feedback: Option<String>,
    },
    /// A message the session takes before its next model call.
    Steer { text: String },
    /// Stop the running turn.
    Cancel,
}

/// What a client sends to `POST` [`crate::ApiPaths::SESSION_CONTROL_ROUTE`].
/// Only the session's owner may send control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlSendRequest {
    pub command: ControlCommand,
}

/// One queued command, addressed to exactly one device.
///
/// `seq` rises per device, so a device that reconnects asks for everything
/// after the last `seq` it acknowledged and replays nothing twice. A command
/// past `expires_at` is not delivered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlEnvelope {
    pub seq: u64,
    pub context_id: ContextId,
    pub device_id: DeviceId,
    pub command: ControlCommand,
    pub sent_by: UserId,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// The commands queued for the calling device after the cursor it named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlBatch {
    pub commands: Vec<ControlEnvelope>,
}

/// A device's acknowledgement: every command up to and including `through`
/// has been taken. The device names only its own queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlAck {
    pub through: u64,
}
