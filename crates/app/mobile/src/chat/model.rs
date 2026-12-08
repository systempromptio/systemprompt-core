//! The chat types the chat slice reports and accepts, as binding types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_harness::client::chat::{
    AttachmentSpec, ChatMessage, HeldCall, SentMessage, Subtask, ToolActivity,
};
use systemprompt_identifiers::engine::SessionId;
use systemprompt_identifiers::{AiToolCallId, CallId, ContextId, MessageId};
use systemprompt_models::agui::MessageRole;
use systemprompt_models::sessions::{HeldTarget, StepUsage};

#[uniffi::remote(Enum)]
pub enum MessageRole {
    User,
    Assistant,
    System,
    Tool,
}

#[uniffi::remote(Record)]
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

#[uniffi::remote(Record)]
pub struct StepUsage {
    pub input: u64,
    pub output: u64,
    pub reasoning: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cost_microdollars: Option<i64>,
}

#[uniffi::remote(Record)]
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

#[uniffi::remote(Record)]
pub struct Subtask {
    pub child_session: SessionId,
    pub tool_call_id: Option<AiToolCallId>,
    pub agent: Option<String>,
    pub description: Option<String>,
    pub child_context: Option<ContextId>,
}

#[uniffi::remote(Record)]
pub struct AttachmentSpec {
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
}

#[uniffi::remote(Record)]
pub struct HeldCall {
    pub call_id: CallId,
    pub tool: String,
    pub target: Option<HeldTarget>,
    pub summary: String,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[uniffi::remote(Record)]
pub struct SentMessage {
    pub message_id: MessageId,
    pub text: String,
    pub attachments: Vec<AttachmentSpec>,
    pub at: DateTime<Utc>,
}
