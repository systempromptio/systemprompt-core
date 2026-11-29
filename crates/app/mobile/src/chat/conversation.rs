//! [`ChatConversation`]: one chat with an agent, its streamed reply
//! assembled into messages, its tool activity and its composer.
//!
//! The first message starts a `Remote` session with the opened
//! attachments as its workspace; each later one steers it. Typed and
//! dictated text land in the same composer and are sent only on
//! [`ChatConversation::send`]; an attachment is checked against the
//! instance's limits before any upload starts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::chat::{
    AttachmentSpec, AttachmentState, ChatMessage, Composer, Conversation, ConversationAction,
    ConversationState, SendFault, SentMessage, ToolActivity,
};
use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::{AgentName, ContextId, DocumentUploadId};

use crate::error::{Limit, MobileError};
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch, SessionEvent, StreamPhase};
use crate::runtime;

/// Where one attachment's upload is: `Refused` names the limit it broke.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AttachmentProgress {
    Opening,
    Opened { upload_id: DocumentUploadId },
    Refused { limit: Limit },
    Failed { fault: FeatureFault },
}

/// One attachment of the composer.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ComposerAttachment {
    pub spec: AttachmentSpec,
    pub progress: AttachmentProgress,
}

/// The text about to be sent and what goes with it. `dictated` says the
/// text holds recognised speech.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ComposerSnapshot {
    pub text: String,
    pub dictated: bool,
    pub attachments: Vec<ComposerAttachment>,
}

/// Why the last send sent nothing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChatSendFault {
    Empty,
    AttachmentsOpening,
    AttachmentsAfterStart,
    Refused { fault: FeatureFault },
}

/// The conversation's state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConversationSnapshot {
    pub phase: FeaturePhase,
    pub agent: AgentName,
    pub context_id: Option<ContextId>,
    pub events: Vec<SessionEvent>,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolActivity>,
    pub stream: StreamPhase,
    pub composer: ComposerSnapshot,
    pub sent: Vec<SentMessage>,
    pub sending: bool,
    pub send_fault: Option<ChatSendFault>,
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
        agent: AgentName,
    ) -> Result<Arc<Self>, MobileError> {
        let machine = Conversation::start(context, agent).map_err(features::not_admitted)?;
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
                .map_err(|fault| features::refusal(&fault))?;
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
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn edit(&self, text: String) -> Result<(), MobileError> {
        self.act(ConversationAction::Edit(text)).await
    }

    pub async fn dictated(&self, text: String) -> Result<(), MobileError> {
        self.act(ConversationAction::Dictated(text)).await
    }

    pub async fn attach(&self, spec: AttachmentSpec) -> Result<(), MobileError> {
        self.act(ConversationAction::Attach(spec)).await
    }

    pub async fn detach(&self, index: u32) -> Result<(), MobileError> {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        self.act(ConversationAction::Detach { index }).await
    }

    pub async fn send(&self) -> Result<(), MobileError> {
        self.act(ConversationAction::Send).await
    }
}

fn snapshot(state: &ConversationState) -> ConversationSnapshot {
    ConversationSnapshot {
        phase: features::phase(&state.phase),
        agent: state.agent.clone(),
        context_id: state.context_id.clone(),
        events: features::events(&state.events),
        messages: state.messages.clone(),
        tools: state.tools.clone(),
        stream: features::stream_phase(&state.stream),
        composer: composer(&state.composer),
        sent: state.sent.clone(),
        sending: state.sending,
        send_fault: state.send_fault.as_ref().map(|refused| match refused {
            SendFault::Empty => ChatSendFault::Empty,
            SendFault::AttachmentsOpening => ChatSendFault::AttachmentsOpening,
            SendFault::AttachmentsAfterStart => ChatSendFault::AttachmentsAfterStart,
            SendFault::Refused(fault) => ChatSendFault::Refused {
                fault: features::fault(fault),
            },
        }),
    }
}

fn composer(composer: &Composer) -> ComposerSnapshot {
    ComposerSnapshot {
        text: composer.text.clone(),
        dictated: composer.dictated,
        attachments: composer
            .attachments
            .iter()
            .map(|attachment| ComposerAttachment {
                spec: attachment.spec.clone(),
                progress: match &attachment.state {
                    AttachmentState::Opening => AttachmentProgress::Opening,
                    AttachmentState::Opened { upload_id } => AttachmentProgress::Opened {
                        upload_id: upload_id.clone(),
                    },
                    AttachmentState::Refused(limit) => AttachmentProgress::Refused {
                        limit: Limit::from(limit.clone()),
                    },
                    AttachmentState::Failed(fault) => AttachmentProgress::Failed {
                        fault: features::fault(fault),
                    },
                },
            })
            .collect(),
    }
}
