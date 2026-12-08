//! What a session's log records of one model step beyond its text: why it
//! ended, what it used and the model that served it, the child session a
//! sub-task started, and who refused a tool call that failed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::engine::{MessageId as EngineMessageId, PartId, SessionId};
use systemprompt_identifiers::{AiToolCallId, ContextId, MessageId};

/// The token counts of one model step and its price when the gateway priced
/// it, as the engine records them. A count this build does not receive
/// reads as zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepUsage {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub reasoning: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_microdollars: Option<i64>,
}

/// A model step ended.
///
/// `message_id` is the engine message the step belongs to and `part_id` its
/// step-finish part. `text_message_ids` are the AG-UI text messages this step
/// ended (their `TEXT_MESSAGE_END` comes just before this event); a step that
/// wrote no text ends none. `reason` is the engine's finish reason in its
/// `snake_case` spelling (`stop`, `length`, `tool_calls`, `content_filter`,
/// `error`, `aborted`, `unknown`), kept as text so a later reason reaches an
/// older reader. `model` is the model that served the step, absent when the
/// writer did not know it. A field this build does not know is ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepFinishedPayload {
    pub part_id: PartId,
    pub message_id: EngineMessageId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_message_ids: Vec<MessageId>,
    pub reason: String,
    #[serde(default)]
    pub usage: StepUsage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// A sub-task started a child session.
///
/// `part_id` is the part that started it: a tool call (`tool_call_id` is
/// then its id, the one its `TOOL_CALL_START` carries) or a sub-task part
/// (no `tool_call_id`). `child_session` is the engine session the sub-task
/// runs in, `agent` the agent it runs and `description` what it was asked
/// to do, each absent when the part did not name it. `child_context` is the
/// instance's own session record of the child, set by the instance when it
/// records the event, so any client can open the child's log. Sent once per
/// part, possibly before the tool call's own events, since a child session
/// starts while the call still runs. A field this build does not know is
/// ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtaskStartedPayload {
    pub part_id: PartId,
    pub child_session: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<AiToolCallId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_context: Option<ContextId>,
}

/// A tool call that failed was refused rather than failing as it ran.
///
/// Sent after the call's `tool_output` (whose `failed` is true).
/// `by` names who stopped it in the engine's spelling (`policy`, `rule`,
/// `rejected` by the person, `aborted` with the run), kept as text so a
/// later kind reaches an older reader; `reason` is the policy's or rule's
/// text or the person's words, when recorded. A field this build does not
/// know is ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolDeniedPayload {
    pub tool_call_id: AiToolCallId,
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
