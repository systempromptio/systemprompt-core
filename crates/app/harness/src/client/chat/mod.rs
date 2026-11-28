//! Chat: the agents a user may talk to ([`Agents`]) and one conversation
//! with its streamed reply, tool activity and composer ([`Conversation`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod agents;
mod composer;
mod conversation;

pub use agents::{Agents, AgentsAction, AgentsState};
pub use composer::{Attachment, AttachmentSpec, AttachmentState, Composer};
pub use conversation::{
    ChatMessage, Conversation, ConversationAction, ConversationState, SendFault, SentMessage,
    ToolActivity,
};
