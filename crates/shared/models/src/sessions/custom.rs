//! The typed custom events a session adds to the AG-UI vocabulary: their
//! names, the reserved prefixes, and the payloads the instance writes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{AgentName, CallId, DeviceId};

use super::approval::{ApprovalDecidedPayload, ApprovalRequestedPayload};
use super::control::DeviceControl;
use super::mode::ExecutionMode;
use super::record::SessionProvenance;
use super::widen::WidenPolicyRequest;

/// The custom event names a session log carries, beside the AG-UI types.
///
/// Who writes them follows the session's provenance. For a session the
/// instance runs, the instance appends every one, `approval_requested` and
/// `approval_decided` included. For a device-reported session the instance
/// appends nothing: on a decision it queues [`super::DeviceControl::Decided`]
/// and the device publishes `approval_requested` and `approval_decided` in
/// its own numbering ([`super::PublishBatch`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionEventName {
    SessionOpened,
    ApprovalRequested,
    ApprovalDecided,
    WideningRequested,
    ControlApplied,
    DeviceOffline,
    DeviceOnline,
}

const RESERVED_PREFIXES: [&str; 5] = ["session_", "approval_", "widening_", "control_", "device_"];

impl SessionEventName {
    #[must_use]
    pub fn is_reserved(name: &str) -> bool {
        RESERVED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionOpened => "session_opened",
            Self::ApprovalRequested => "approval_requested",
            Self::ApprovalDecided => "approval_decided",
            Self::WideningRequested => "widening_requested",
            Self::ControlApplied => "control_applied",
            Self::DeviceOffline => "device_offline",
            Self::DeviceOnline => "device_online",
        }
    }
}

/// The first event of every session: its mode and who keeps its record. A
/// client shows both on the session, always.
///
/// `agent` names the agent the session runs. A device publishes this event
/// at position 0 of a local session, and the instance creates the
/// device-reported record from it; a record written before the field existed
/// reads with none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionOpenedPayload {
    pub mode: ExecutionMode,
    pub provenance: SessionProvenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentName>,
}

/// A control command the running session took effect on, recorded so every
/// client sees what was sent and when it applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlAppliedPayload {
    pub command: DeviceControl,
    pub applied_at: DateTime<Utc>,
}

/// The device running a local session stopped or resumed answering. Other
/// clients show the session as offline until `DeviceOnline`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DevicePresencePayload {
    pub device_id: DeviceId,
    pub at: DateTime<Utc>,
}

/// The typed body of a session's custom events: the `name` and `value` of an
/// AG-UI `CUSTOM` event, decoded. The tag spellings are
/// [`SessionEventName::as_str`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "name", content = "value", rename_all = "snake_case")]
pub enum SessionCustomEvent {
    SessionOpened(SessionOpenedPayload),
    ApprovalRequested(ApprovalRequestedPayload),
    ApprovalDecided(ApprovalDecidedPayload),
    WideningRequested(WidenPolicyRequest),
    ControlApplied(ControlAppliedPayload),
    DeviceOffline(DevicePresencePayload),
    DeviceOnline(DevicePresencePayload),
}

impl SessionCustomEvent {
    #[must_use]
    pub const fn held_call(&self) -> Option<&CallId> {
        match self {
            Self::ApprovalRequested(payload) => Some(&payload.approval.call_id),
            Self::ApprovalDecided(payload) => Some(&payload.call_id),
            Self::WideningRequested(request) => Some(&request.call_id),
            Self::SessionOpened(_)
            | Self::ControlApplied(_)
            | Self::DeviceOffline(_)
            | Self::DeviceOnline(_) => None,
        }
    }

    #[must_use]
    pub const fn name(&self) -> SessionEventName {
        match self {
            Self::SessionOpened(_) => SessionEventName::SessionOpened,
            Self::ApprovalRequested(_) => SessionEventName::ApprovalRequested,
            Self::ApprovalDecided(_) => SessionEventName::ApprovalDecided,
            Self::WideningRequested(_) => SessionEventName::WideningRequested,
            Self::ControlApplied(_) => SessionEventName::ControlApplied,
            Self::DeviceOffline(_) => SessionEventName::DeviceOffline,
            Self::DeviceOnline(_) => SessionEventName::DeviceOnline,
        }
    }
}
