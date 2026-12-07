//! What a session's log records of one model step beyond its text: why it
//! ended, what it used and the model that served it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::MessageId;
use systemprompt_identifiers::engine::{MessageId as EngineMessageId, PartId};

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
/// snake_case spelling (`stop`, `length`, `tool_calls`, `content_filter`,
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
