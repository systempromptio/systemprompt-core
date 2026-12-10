//! The typed custom events a session adds to the AG-UI vocabulary: their
//! names, the reserved prefixes, and the payloads the instance writes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::engine::{PartId, PermissionId, QuestionId};
use systemprompt_identifiers::{AgentName, AiToolCallId, CallId, DeviceId};

use super::approval::{ApprovalDecidedPayload, ApprovalRequestedPayload};
use super::artifact::ArtifactUpdatedPayload;
use super::control::DeviceControl;
use super::mode::ExecutionMode;
use super::record::{EngineChangedPayload, SessionProvenance};
use super::reference::ReferencesRecordedPayload;
use super::reply::RemoteReply;
use super::step::{StepFinishedPayload, SubtaskStartedPayload, ToolDeniedPayload};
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
    QuestionAsked,
    QuestionAnswered,
    PermissionReplied,
    TodosUpdated,
    Reasoning,
    ToolOutput,
    ArtifactUpdated,
    DeskRequested,
    DeskWithdrawn,
    StepFinished,
    SubtaskStarted,
    ToolDenied,
    ReferencesRecorded,
    EngineChanged,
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
            Self::QuestionAsked => "question_asked",
            Self::QuestionAnswered => "question_answered",
            Self::PermissionReplied => "permission_replied",
            Self::TodosUpdated => "todos_updated",
            Self::Reasoning => "reasoning",
            Self::ToolOutput => "tool_output",
            Self::ArtifactUpdated => "artifact_updated",
            Self::DeskRequested => "desk_requested",
            Self::DeskWithdrawn => "desk_withdrawn",
            Self::StepFinished => "step_finished",
            Self::SubtaskStarted => "subtask_started",
            Self::ToolDenied => "tool_denied",
            Self::ReferencesRecorded => "references_recorded",
            Self::EngineChanged => "engine_changed",
        }
    }
}

/// The engine asked the person one or more questions; the session waits for
/// a `ClientControl::Answer` naming `question_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionAskedPayload {
    pub question_id: QuestionId,
    // JSON: the engine's `session::run::Question` list; `session` is a
    // feature this module does not require.
    pub questions: Value,
}

/// A question request was answered (one list per question) or dismissed
/// (`answers` absent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionAnsweredPayload {
    pub question_id: QuestionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<Vec<Vec<String>>>,
}

/// The engine took a reply to a permission request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionRepliedPayload {
    pub permission_id: PermissionId,
    pub reply: RemoteReply,
}

/// The session's todo list as it now stands, whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TodosUpdatedPayload {
    // JSON: the engine's `session::Todo` list.
    pub todos: Value,
}

/// The model's reasoning for one part, whole as it now stands: a client
/// replaces what it holds under `part_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReasoningPayload {
    pub part_id: PartId,
    pub text: String,
}

/// What a finished tool call returned, or the error it failed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolOutputPayload {
    pub tool_call_id: AiToolCallId,
    pub tool: String,
    pub output: String,
    pub failed: bool,
}

/// A chat tool put a request on the session's desk (a routine proposal, a
/// change to confirm) and waits for a `ClientControl::Desk` naming
/// `request_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskRequestedPayload {
    pub request_id: String,
    // JSON: the routines `ChatRequest` as the desk holds it; the models crate
    // does not depend on the routines crate.
    pub request: Value,
}

/// A desk request was taken back before the person answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeskWithdrawnPayload {
    pub request_id: String,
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
    ApprovalRequested(Box<ApprovalRequestedPayload>),
    ApprovalDecided(ApprovalDecidedPayload),
    WideningRequested(WidenPolicyRequest),
    ControlApplied(ControlAppliedPayload),
    DeviceOffline(DevicePresencePayload),
    DeviceOnline(DevicePresencePayload),
    QuestionAsked(QuestionAskedPayload),
    QuestionAnswered(QuestionAnsweredPayload),
    PermissionReplied(PermissionRepliedPayload),
    TodosUpdated(TodosUpdatedPayload),
    Reasoning(ReasoningPayload),
    ToolOutput(ToolOutputPayload),
    ArtifactUpdated(ArtifactUpdatedPayload),
    DeskRequested(DeskRequestedPayload),
    DeskWithdrawn(DeskWithdrawnPayload),
    StepFinished(StepFinishedPayload),
    SubtaskStarted(SubtaskStartedPayload),
    ToolDenied(ToolDeniedPayload),
    ReferencesRecorded(ReferencesRecordedPayload),
    EngineChanged(EngineChangedPayload),
}

impl SessionCustomEvent {
    #[must_use]
    pub fn held_call(&self) -> Option<&CallId> {
        match self {
            Self::ApprovalRequested(payload) => Some(&payload.approval.call_id),
            Self::ApprovalDecided(payload) => Some(&payload.call_id),
            Self::WideningRequested(request) => Some(&request.call_id),
            Self::SessionOpened(_)
            | Self::ControlApplied(_)
            | Self::DeviceOffline(_)
            | Self::DeviceOnline(_)
            | Self::QuestionAsked(_)
            | Self::QuestionAnswered(_)
            | Self::PermissionReplied(_)
            | Self::TodosUpdated(_)
            | Self::Reasoning(_)
            | Self::ToolOutput(_)
            | Self::ArtifactUpdated(_)
            | Self::DeskRequested(_)
            | Self::DeskWithdrawn(_)
            | Self::StepFinished(_)
            | Self::SubtaskStarted(_)
            | Self::ToolDenied(_)
            | Self::ReferencesRecorded(_)
            | Self::EngineChanged(_) => None,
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
            Self::QuestionAsked(_) => SessionEventName::QuestionAsked,
            Self::QuestionAnswered(_) => SessionEventName::QuestionAnswered,
            Self::PermissionReplied(_) => SessionEventName::PermissionReplied,
            Self::TodosUpdated(_) => SessionEventName::TodosUpdated,
            Self::Reasoning(_) => SessionEventName::Reasoning,
            Self::ToolOutput(_) => SessionEventName::ToolOutput,
            Self::ArtifactUpdated(_) => SessionEventName::ArtifactUpdated,
            Self::DeskRequested(_) => SessionEventName::DeskRequested,
            Self::DeskWithdrawn(_) => SessionEventName::DeskWithdrawn,
            Self::StepFinished(_) => SessionEventName::StepFinished,
            Self::SubtaskStarted(_) => SessionEventName::SubtaskStarted,
            Self::ToolDenied(_) => SessionEventName::ToolDenied,
            Self::ReferencesRecorded(_) => SessionEventName::ReferencesRecorded,
            Self::EngineChanged(_) => SessionEventName::EngineChanged,
        }
    }
}
