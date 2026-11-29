//! The chat slice: the agents the caller may talk to
//! ([`AgentDirectory`]), their past conversations ([`ChatHistory`]) and
//! one conversation with its streamed reply ([`ChatConversation`]).
//!
//! Releasing a conversation closes its stream; the stream closes with the
//! app in the background and resumes from its last event in the
//! foreground.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod agents;
mod conversation;
mod history;
mod model;
mod snapshot;

pub(crate) use agents::profile;

use std::sync::Arc;

use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::{AgentName, ContextId};

pub use agents::{
    AgentDirectory, AgentDirectoryListener, AgentDirectorySnapshot, AgentProfile, AgentSkillProfile,
};
pub use conversation::{ChatConversation, ConversationListener};
pub use history::{
    ChatHistory, ChatHistoryListener, ChatHistorySnapshot, ConversationStatus, PastConversation,
};
pub use snapshot::{
    AttachmentProgress, ChatSendFault, ComposerAttachment, ComposerSnapshot, ConversationSnapshot,
    TranscriptItem,
};

use crate::app::{App, Feature};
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
        let (_signed_in, context) = features::admitted(self, Feature::Chat)?;
        Ok(Arc::new(Chat { context }))
    }
}

#[uniffi::export]
impl Chat {
    pub fn agents(&self) -> Result<Arc<AgentDirectory>, MobileError> {
        AgentDirectory::build(features::live(&self.context)?)
    }

    pub fn history(&self) -> Result<Arc<ChatHistory>, MobileError> {
        ChatHistory::build(features::live(&self.context)?)
    }

    pub fn start(&self, agent: AgentName) -> Result<Arc<ChatConversation>, MobileError> {
        ChatConversation::start(features::live(&self.context)?, agent)
    }

    pub async fn open(&self, context_id: ContextId) -> Result<Arc<ChatConversation>, MobileError> {
        ChatConversation::open(features::live(&self.context)?.clone(), context_id).await
    }
}
