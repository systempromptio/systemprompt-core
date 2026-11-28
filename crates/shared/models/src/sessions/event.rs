//! The session log: ordered AG-UI events with a sequence number, and the
//! typed custom events a session adds to the AG-UI vocabulary.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::DeviceId;

use super::approval::{ApprovalDecidedPayload, ApprovalRequestedPayload};
use super::control::ControlCommand;
use super::mode::ExecutionMode;
use super::record::SessionProvenance;
use super::widen::WidenPolicyRequest;
use crate::agui::AgUiEvent;

/// A position in one session's log. Numbers start at 0, rise by one per
/// event and are never reused, so a client that has seen `n` resumes from
/// `n + 1` and sees no gap and no duplicate. Sent as the SSE event id and
/// read back from `Last-Event-ID`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
pub struct SessionCursor(pub u64);

impl SessionCursor {
    /// The cursor after this one.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

/// Which turn of a session an event belongs to. The log is one ordered
/// sequence per turn; turns are numbered from 0.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
pub struct TurnIndex(pub u32);

/// One entry of a session's log: an AG-UI event at its position.
///
/// The event set is the AG-UI vocabulary core already defines (run and step
/// lifecycle, text, reasoning, tool calls, state snapshot and delta,
/// custom); what a session adds travels as a `CUSTOM` event whose name is a
/// [`SessionEventName`] and whose value is the matching
/// [`SessionCustomEvent`] body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEvent {
    pub seq: SessionCursor,
    pub turn: TurnIndex,
    pub event: AgUiEvent,
}

/// The custom event names a session log carries, beside the AG-UI types.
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

impl SessionEventName {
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionOpenedPayload {
    pub mode: ExecutionMode,
    pub provenance: SessionProvenance,
}

/// A control command the running session took effect on, recorded so every
/// client sees what was sent and when it applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlAppliedPayload {
    pub command: ControlCommand,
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
