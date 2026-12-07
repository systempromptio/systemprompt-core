//! Chat: the agents a user may talk to ([`Agents`]), their past
//! conversations ([`History`]) and one conversation with its streamed
//! reply, tool activity, held calls and composer ([`Conversation`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod composer;
mod conversation;
mod history;

pub use crate::client::agents::{Agents, AgentsAction, AgentsState};
pub use composer::{Attachment, AttachmentFile, AttachmentSpec, AttachmentState, Composer};
pub use conversation::{
    ArtifactRef, ChatMessage, Conversation, ConversationAction, ConversationState, DeskRequest,
    HeldCall, MAX_KEPT_EVENTS, PendingQuestion, Reasoning, SendFault, SentMessage, Subtask,
    ToolActivity, ToolOutput, TranscriptEntry,
};
pub use history::{History, HistoryAction, HistoryChange, HistoryState};
