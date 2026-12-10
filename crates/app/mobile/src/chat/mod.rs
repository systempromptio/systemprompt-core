//! The chat slice: the agents the caller may talk to
//! ([`AgentDirectory`], which `App::agents` also hands out without chat),
//! their past conversations ([`ChatHistory`]) and
//! one conversation with its streamed reply ([`ChatConversation`]).
//!
//! Releasing a conversation closes its stream; the stream closes with the
//! app in the background and resumes from its last event in the
//! foreground.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod conversation;
mod history;
mod model;
mod snapshot;

use std::sync::Arc;

use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::{AgentName, ContextId};

pub use conversation::{ChatConversation, ChatDeskDecision, ChatPermitReply, ConversationListener};
pub use history::{
    ChatHistory, ChatHistoryListener, ChatHistorySnapshot, ConversationChange, ConversationStatus,
    PastConversation,
};
pub use snapshot::{
    AttachmentProgress, ChatArtifact, ChatContextRef, ChatDeskRequest, ChatPlan, ChatQuestion,
    ChatQuestionItem, ChatQuestionOption, ChatReasoning, ChatReference, ChatSendFault, ChatTodo,
    ChatToolOutput, ChatWidening, ComposerAttachment, ComposerSnapshot, ConversationSnapshot,
    TranscriptItem,
};
use systemprompt_harness::client::core::features::CHAT;

use crate::agents::AgentDirectory;
use crate::app::App;
use crate::error::MobileError;
use crate::features;

/// The chat slice of the signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Chat {
    context: ClientContext,
}

#[uniffi::export]
impl App {
    pub fn chat(&self) -> Result<Arc<Chat>, MobileError> {
        let (_signed_in, context) = features::admitted(self, CHAT)?;
        Ok(Arc::new(Chat { context }))
    }
}

#[uniffi::export]
impl Chat {
    pub fn agents(&self) -> Result<Arc<AgentDirectory>, MobileError> {
        Ok(AgentDirectory::build(features::live(&self.context)?))
    }

    pub fn history(&self) -> Result<Arc<ChatHistory>, MobileError> {
        ChatHistory::build(features::live(&self.context)?)
    }

    pub fn start(&self, agent: AgentName) -> Result<Arc<ChatConversation>, MobileError> {
        ChatConversation::start(features::live(&self.context)?, Some(agent))
    }

    pub fn start_default(&self) -> Result<Arc<ChatConversation>, MobileError> {
        ChatConversation::start(features::live(&self.context)?, None)
    }

    pub async fn open(&self, context_id: ContextId) -> Result<Arc<ChatConversation>, MobileError> {
        ChatConversation::open(features::live(&self.context)?.clone(), context_id).await
    }
}
