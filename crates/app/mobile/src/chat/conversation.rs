//! [`ChatConversation`]: one chat with an agent, its streamed reply
//! assembled into messages, its tool activity, the calls it holds for
//! approval, one ordered transcript and its composer.
//!
//! The first message starts a `Remote` session with the uploaded
//! attachments as its workspace; each later one steers it, and `stop`
//! cancels it. Typed and dictated text land in the same composer and are sent
//! only on [`ChatConversation::send`]; an attachment is checked against the
//! instance's limits before any upload starts, then uploaded part by part.
//! A stream that failed resumes from its last event on
//! [`ChatConversation::retry`]. What the person has open goes beside the
//! next message ([`ChatConversation::set_context`]); the agent's questions,
//! permission requests and desk requests are answered with
//! [`ChatConversation::answer`], [`ChatConversation::permit`] and
//! [`ChatConversation::desk`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::chat::{AttachmentFile, Conversation, ConversationAction};
use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_identifiers::{AgentName, ContextId, ModelId};
use systemprompt_models::ai::{ApprovalStance, EffortLevel};
use systemprompt_models::sessions::{DeskDecision, RemoteReply};

use super::snapshot::{ChatContextRef, ConversationSnapshot, snapshot};
use crate::error::MobileError;
use crate::features::{self, FeatureWatch};
use crate::runtime;

/// How the person answers a permission request.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChatPermitReply {
    Once,
    Always,
    Reject { feedback: Option<String> },
}

/// How the person answers a desk request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChatDeskDecision {
    Accept,
    Reject,
    Decline,
}

/// Told every state the conversation reports, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait ConversationListener: Send + Sync {
    fn changed(&self, state: ConversationSnapshot);
}

/// One conversation, followed while this is held.
#[derive(Debug, uniffi::Object)]
pub struct ChatConversation {
    machine: Conversation,
}

impl ChatConversation {
    pub(crate) fn start(
        context: &ClientContext,
        agent: Option<AgentName>,
    ) -> Result<Arc<Self>, MobileError> {
        let machine = agent
            .map_or_else(
                || Conversation::start_default(context),
                |agent| Conversation::start(context, agent),
            )
            .map_err(features::not_admitted)?;
        Ok(Arc::new(Self { machine }))
    }

    pub(crate) async fn open(
        context: ClientContext,
        context_id: ContextId,
    ) -> Result<Arc<Self>, MobileError> {
        runtime::run(async move {
            let machine = Conversation::open(&context, context_id)
                .await
                .map_err(features::not_admitted)?
                .map_err(|fault| MobileError::Faulted {
                    fault: features::fault(&fault),
                })?;
            Ok(Arc::new(Self { machine }))
        })
        .await
    }

    fn act(&self, action: ConversationAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl ChatConversation {
    pub fn state(&self) -> ConversationSnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn ConversationListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch_coalesced(
            self.machine.cell().clone(),
            snapshot,
            move |state| listener.changed(state),
            features::COALESCE,
        )
        .await
    }

    pub async fn edit(&self, text: String) -> Result<(), MobileError> {
        self.act(ConversationAction::Edit(text)).await
    }

    pub async fn dictated(&self, text: String) -> Result<(), MobileError> {
        self.act(ConversationAction::Dictated(text)).await
    }

    pub async fn attach(
        &self,
        name: String,
        mime: String,
        content: Vec<u8>,
    ) -> Result<(), MobileError> {
        self.act(ConversationAction::Attach(AttachmentFile {
            name,
            mime,
            content,
        }))
        .await
    }

    pub async fn detach(&self, index: u32) -> Result<(), MobileError> {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        self.act(ConversationAction::Detach { index }).await
    }

    pub async fn send(&self) -> Result<(), MobileError> {
        self.act(ConversationAction::Send).await
    }

    pub async fn stop(&self) -> Result<(), MobileError> {
        self.act(ConversationAction::Stop).await
    }

    pub async fn retry(&self) -> Result<(), MobileError> {
        self.act(ConversationAction::Retry).await
    }

    pub async fn set_context(&self, context: Vec<ChatContextRef>) -> Result<(), MobileError> {
        let context = context.into_iter().map(Into::into).collect();
        self.act(ConversationAction::Context(context)).await
    }

    pub async fn set_agent(&self, agent: Option<AgentName>) -> Result<(), MobileError> {
        self.act(ConversationAction::Agent(agent)).await
    }

    pub async fn set_resume_agent(&self, agent: Option<AgentName>) -> Result<(), MobileError> {
        self.act(ConversationAction::ResumeAgent(agent)).await
    }

    pub async fn set_model(&self, model: Option<ModelId>) -> Result<(), MobileError> {
        self.act(ConversationAction::Model(model)).await
    }

    pub async fn set_effort(&self, effort: Option<EffortLevel>) -> Result<(), MobileError> {
        self.act(ConversationAction::Effort(effort)).await
    }

    pub async fn set_approval(&self, approval: Option<ApprovalStance>) -> Result<(), MobileError> {
        self.act(ConversationAction::Approval(approval)).await
    }

    pub async fn set_activate(&self, tools: Vec<String>) -> Result<(), MobileError> {
        self.act(ConversationAction::Activate(tools)).await
    }

    pub async fn answer(
        &self,
        question_id: QuestionId,
        answers: Vec<Vec<String>>,
    ) -> Result<(), MobileError> {
        self.act(ConversationAction::Answer {
            question_id,
            answers,
        })
        .await
    }

    pub async fn permit(
        &self,
        permission_id: PermissionId,
        reply: ChatPermitReply,
    ) -> Result<(), MobileError> {
        let reply = match reply {
            ChatPermitReply::Once => RemoteReply::Once,
            ChatPermitReply::Always => RemoteReply::Always,
            ChatPermitReply::Reject { feedback } => RemoteReply::Reject { feedback },
        };
        self.act(ConversationAction::Permit {
            permission_id,
            reply,
        })
        .await
    }

    pub async fn desk(
        &self,
        request_id: String,
        decision: ChatDeskDecision,
        text: String,
    ) -> Result<(), MobileError> {
        let decision = match decision {
            ChatDeskDecision::Accept => DeskDecision::Accept,
            ChatDeskDecision::Reject => DeskDecision::Reject,
            ChatDeskDecision::Decline => DeskDecision::Decline,
        };
        self.act(ConversationAction::Desk {
            request_id,
            decision,
            text,
        })
        .await
    }
}
