//! The control downlink: what the owner may send a running session, and what
//! a device is sent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_identifiers::{AgentName, CallId, ContextId, DeviceId, MessageId, UserId};

use super::approval::{ApprovalDecisionResponse, ApprovalOutcome, DecisionRecording};
use super::reply::RemoteReply;

/// Something the person had open when they wrote a message.
///
/// A page, a document, a schedule, a run. Sent beside the text, never inside
/// it; the runtime that runs the session adds it to the turn as context.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRef {
    pub kind: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl ResourceRef {
    #[must_use]
    pub fn fold_into(text: &str, context: &[Self]) -> String {
        if context.is_empty() {
            return text.to_owned();
        }
        let lines: Vec<String> = context
            .iter()
            .map(|resource| {
                resource.title.as_ref().map_or_else(
                    || format!("- {} ({})", resource.kind, resource.id),
                    |title| format!("- {} \"{}\" ({})", resource.kind, title, resource.id),
                )
            })
            .collect();
        format!(
            "{text}\n\n<context>\nThe person had this open while writing:\n{}\n</context>",
            lines.join("\n")
        )
    }
}

/// How the person answered a request a chat tool put on the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeskDecision {
    Accept,
    Reject,
    Decline,
}

/// What a client may send a running session: low-volume control, never tool
/// execution and never a decision.
///
/// A steer carries the client's `message_id`, one per thing the person said
/// and the same on every retry of it: it is the message's id in the session's
/// log, and a steer whose id the log already holds is answered as accepted
/// and neither recorded nor run again. A steer's `activate` names deferred
/// tools (wildcard patterns) the session loads from that message on, and its
/// `agent`, when named, is the agent that message runs as (the session keeps
/// it); a steer that names none runs as the session's agent. A steer's
/// `resume_agent` matters only when that message runs as the engine's `plan`
/// agent: it is the agent the session continues as once the person accepts the
/// plan; absent, the engine picks the session's last other agent, then the
/// default.
///
/// A held call is decided only on
/// `POST` [`crate::ApiPaths::APPROVAL_DECISION_ROUTE`], the one path that
/// records a decision ([`DecisionRecording`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClientControl {
    Steer {
        message_id: MessageId,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        context: Vec<ResourceRef>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        activate: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume_agent: Option<AgentName>,
    },
    Cancel,
    Answer {
        question_id: QuestionId,
        answers: Vec<Vec<String>>,
    },
    Permit {
        permission_id: PermissionId,
        reply: RemoteReply,
    },
    Desk {
        request_id: String,
        decision: DeskDecision,
        #[serde(default)]
        text: String,
    },
}

/// A decision the instance recorded, as the device that holds the call is
/// told of it.
///
/// Built only from an [`ApprovalDecisionResponse`] whose
/// `recording` is `Recorded`, or from a timeout the instance recorded, so a
/// device never receives a decision the approval store does not hold.
///
/// `input_hash` is the hash of the input the held call was allowed with,
/// so the engine that runs it refuses the allow for any other input. A
/// record written before the field existed reads with none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedDecision {
    call_id: CallId,
    outcome: ApprovalOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input_hash: Option<String>,
}

impl RecordedDecision {
    #[must_use]
    pub fn from_recorded(response: &ApprovalDecisionResponse) -> Option<Self> {
        (response.recording == DecisionRecording::Recorded).then(|| Self {
            call_id: response.call_id.clone(),
            outcome: response.outcome.clone(),
            input_hash: None,
        })
    }

    #[must_use]
    pub fn bound_to(mut self, input_hash: String) -> Self {
        self.input_hash = Some(input_hash);
        self
    }

    #[must_use]
    pub const fn timed_out(call_id: CallId) -> Self {
        Self {
            call_id,
            outcome: ApprovalOutcome::TimedOut,
            input_hash: None,
        }
    }

    #[must_use]
    pub const fn call_id(&self) -> &CallId {
        &self.call_id
    }

    #[must_use]
    pub const fn outcome(&self) -> &ApprovalOutcome {
        &self.outcome
    }

    #[must_use]
    pub fn input_hash(&self) -> Option<&str> {
        self.input_hash.as_deref()
    }
}

/// What a device running a local session is sent. `Steer` and `Cancel` are
/// the owner's [`ClientControl`] passed on; `Decided` is built by the server
/// alone, after the approval store recorded the decision.
///
/// For a device-reported session this command is the whole of what the
/// instance does with a decision: it writes no `approval_decided` event,
/// because it appends to a session's log only for instance provenance. The
/// device applies the outcome and publishes the `approval_requested` and
/// `approval_decided` events itself, in its own numbering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeviceControl {
    Steer {
        message_id: MessageId,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        context: Vec<ResourceRef>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        activate: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume_agent: Option<AgentName>,
    },
    Cancel,
    Decided(RecordedDecision),
    Answer {
        question_id: QuestionId,
        answers: Vec<Vec<String>>,
    },
    Permit {
        permission_id: PermissionId,
        reply: RemoteReply,
    },
    Desk {
        request_id: String,
        decision: DeskDecision,
        #[serde(default)]
        text: String,
    },
}

impl DeviceControl {
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Steer { .. } => "steer",
            Self::Cancel => "cancel",
            Self::Decided(_) => "decided",
            Self::Answer { .. } => "answer",
            Self::Permit { .. } => "permit",
            Self::Desk { .. } => "desk",
        }
    }
}

impl From<RecordedDecision> for DeviceControl {
    fn from(decision: RecordedDecision) -> Self {
        Self::Decided(decision)
    }
}

/// What a client sends to `POST` [`crate::ApiPaths::SESSION_CONTROL_ROUTE`].
/// Only the session's owner may send control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlSendRequest {
    pub command: ClientControl,
}

/// What `POST` [`crate::ApiPaths::SESSION_CONTROL_ROUTE`] answers with `202`.
///
/// `message_id` names an accepted steer, also one an earlier send with the
/// same id already placed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlAccepted {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<MessageId>,
}

/// One queued command, addressed to exactly one device: the device the
/// session record names (the queue's foreign key is `(context_id,
/// device_id)` on `session_records`).
///
/// `seq` rises per device, so a device that reconnects asks for everything
/// after the last `seq` it acknowledged and replays nothing twice. A command
/// past `expires_at` is not delivered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlEnvelope {
    pub seq: u64,
    pub context_id: ContextId,
    pub device_id: DeviceId,
    pub command: DeviceControl,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_by: Option<UserId>,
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
