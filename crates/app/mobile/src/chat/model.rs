//! The chat types the chat slice reports and accepts, as binding types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_harness::client::chat::{AttachmentSpec, ChatMessage, SentMessage, ToolActivity};
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::MessageRole;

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
}

#[uniffi::remote(Record)]
pub struct ToolActivity {
    pub tool_call_id: AiToolCallId,
    pub name: String,
    pub arguments: String,
    pub finished: bool,
    pub has_result: bool,
}

#[uniffi::remote(Record)]
pub struct AttachmentSpec {
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
}

#[uniffi::remote(Record)]
pub struct SentMessage {
    pub text: String,
    pub attachments: Vec<AttachmentSpec>,
    pub at: DateTime<Utc>,
}
