//! The values a conversation reports: its messages, tool activity, sent
//! messages, the calls held for approval, one ordered transcript over them,
//! and why a send or a stop did nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AiToolCallId, CallId, MessageId};
use systemprompt_models::agui::MessageRole;

use crate::client::chat::composer::AttachmentSpec;
use crate::client::core::Fault;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub message_id: MessageId,
    pub role: MessageRole,
    pub text: String,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolActivity {
    pub tool_call_id: AiToolCallId,
    pub name: String,
    pub arguments: String,
    pub finished: bool,
    pub has_result: bool,
}

/// A message this device sent, as it was sent: `attachments` holds only the
/// completed uploads it referenced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMessage {
    pub text: String,
    pub attachments: Vec<AttachmentSpec>,
    pub at: DateTime<Utc>,
}

/// A call of this conversation's session held for its owner's decision.
///
/// As the session's `approval_requested` event names it: the tool and the
/// instance's redacted summary of its input. It leaves the list on the
/// matching `approval_decided`. `call_id` is the approval's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldCall {
    pub call_id: CallId,
    pub tool: String,
    pub summary: String,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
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
}
