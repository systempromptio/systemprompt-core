//! The values a conversation reports: its messages, tool activity, sent
//! messages, the calls held for approval, one ordered transcript over them,
//! and why a send or a stop did nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::engine::{PartId, QuestionId, SessionId};
use systemprompt_identifiers::{AiToolCallId, ArtifactId, CallId, ContextId, MessageId};
use systemprompt_models::agui::MessageRole;
use systemprompt_models::session::ArtifactBody;
use systemprompt_models::session::run::Question;
use systemprompt_models::sessions::{HeldTarget, StepUsage};

use crate::client::chat::composer::AttachmentSpec;
use crate::client::core::Fault;

/// One text message of the conversation.
///
/// `created_at` and `completed_at` are the times its start and end were
/// recorded, from the live events or the snapshot's marks; absent when neither
/// carried them. `usage`, `model` and `finish` are the usage, serving model and
/// finish reason of the model step that ended it, from its `step_finished`
/// event or the snapshot's marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub message_id: MessageId,
    pub role: MessageRole,
    pub text: String,
    pub complete: bool,
    pub created_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub usage: Option<StepUsage>,
    pub model: Option<String>,
    pub finish: Option<String>,
}

/// One tool call of the conversation.
///
/// `created_at` is when it started, `completed_at` when its result was
/// recorded, `failed` the `failed` of its `tool_output`, `denied` true when
/// a `tool_denied` says it was refused rather than failing as it ran, and
/// `child_session` the session a sub-task it started runs in and
/// `child_context` the instance's session record of it, each absent until
/// known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolActivity {
    pub tool_call_id: AiToolCallId,
    pub name: String,
    pub arguments: String,
    pub finished: bool,
    pub has_result: bool,
    pub created_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub failed: Option<bool>,
    pub denied: Option<bool>,
    pub child_session: Option<SessionId>,
    pub child_context: Option<ContextId>,
}

/// A message this device sent, as it was sent: `attachments` holds only the
/// completed uploads it referenced, and `message_id` is the key a re-send of
/// it carries again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMessage {
    pub message_id: MessageId,
    pub text: String,
    pub attachments: Vec<AttachmentSpec>,
    pub at: DateTime<Utc>,
}

/// A call of this conversation's session held for its owner's decision.
///
/// As the session's `approval_requested` event names it: the tool and the
/// instance's redacted summary of its input. It leaves the list on the
/// matching `approval_decided`. `call_id` is the approval's key. `target`
/// is the managed MCP server and tool the call would run, as the approval
/// names it, when it names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldCall {
    pub call_id: CallId,
    pub tool: String,
    pub target: Option<HeldTarget>,
    pub summary: String,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// Questions the session's engine asked, waiting for an `Answer`. They leave
/// the list on the matching `question_answered`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingQuestion {
    pub question_id: QuestionId,
    pub questions: Vec<Question>,
}

/// A request a chat tool put on the session's desk (a routine proposal, a
/// change to confirm), waiting for a `Desk` answer. `request` is the
/// routines `ChatRequest` as JSON; `summary` its kind, for a card head.
#[derive(Debug, Clone, PartialEq)]
pub struct DeskRequest {
    pub request_id: String,
    pub summary: String,
    // JSON: the routines ChatRequest, rendered by the card that shows it.
    pub request: serde_json::Value,
}

/// What a finished tool call returned, or the error it failed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub tool_call_id: AiToolCallId,
    pub tool: String,
    pub output: String,
    pub failed: bool,
}

/// The model's reasoning for one part, whole as it now stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reasoning {
    pub part_id: PartId,
    pub text: String,
}

/// An artifact the agent built or changed, at its latest version, with its
/// body when the session carried it.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtifactRef {
    pub artifact_id: ArtifactId,
    pub kind: String,
    pub title: String,
    pub version: u32,
    pub body: Option<ArtifactBody>,
}

/// A sub-task the session started.
///
/// Kept in the order its `subtask_started` arrived: the child session it runs
/// in, the tool call that started it when one did, and the agent and
/// description when the part named them, and the instance's session record
/// of the child (`child_context`) once the instance named it. From a snapshot
/// only a tool call's child session, agent and record are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtask {
    pub child_session: SessionId,
    pub tool_call_id: Option<AiToolCallId>,
    pub agent: Option<String>,
    pub description: Option<String>,
    pub child_context: Option<ContextId>,
}

/// One item of the conversation in the order it happened: an index into
/// `sent`, `messages` or `tools`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscriptEntry {
    Sent { index: usize },
    Message { index: usize },
    Tool { index: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendFault {
    Empty,
    AttachmentsUploading,
    AttachmentsRefused,
    AttachmentsAfterStart,
    Refused(Fault),
    RunFailed { message: String },
}
