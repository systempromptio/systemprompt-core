//! [`Conversation`]: one chat with an agent. Its stream is owned here: the
//! reply arrives as text deltas assembled into messages, and tool activity
//! with its (redacted) arguments, in log order with no duplicate and no gap
//! across a dropped connection, a background pause and a resume.
//!
//! A new conversation starts a `Remote` session with the first message and
//! the opened attachments as its workspace; each later message steers the
//! running session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use systemprompt_identifiers::{AgentName, AiToolCallId, ContextId, MessageId};
use systemprompt_models::agui::MessageRole;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::sessions::SessionCursor;

use crate::client::chat::composer::{AttachmentSpec, Composer};
use crate::client::core::{
    ClientContext, Fault, Follower, NotAdmitted, ObservedEvent, Phase, StateCell, StreamPhase,
};

mod send;

mod events;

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

/// A message this device sent, as it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMessage {
    pub text: String,
    pub attachments: Vec<AttachmentSpec>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendFault {
    Empty,
    AttachmentsOpening,
    AttachmentsAfterStart,
    Refused(Fault),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConversationState {
    pub phase: Phase,
    pub agent: AgentName,
    pub context_id: Option<ContextId>,
    pub events: Vec<ObservedEvent>,
    pub cursor: Option<SessionCursor>,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolActivity>,
    pub stream: StreamPhase,
    pub composer: Composer,
    pub sent: Vec<SentMessage>,
    pub sending: bool,
    pub send_fault: Option<SendFault>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationAction {
    Edit(String),
    Dictated(String),
    Attach(AttachmentSpec),
    Detach { index: usize },
    Send,
}

/// One conversation. Dropping the last clone closes its stream.
#[derive(Debug, Clone)]
pub struct Conversation {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    cell: StateCell<ConversationState>,
    context: ClientContext,
    follower: Mutex<Option<Follower>>,
}

impl Conversation {
    pub fn start(context: &ClientContext, agent: AgentName) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Chat)?;
        Ok(Self::build(context, agent, None, Phase::Empty))
    }

    pub async fn open(
        context: &ClientContext,
        context_id: ContextId,
    ) -> Result<Result<Self, Fault>, NotAdmitted> {
        context.require(PhoneFeature::Chat)?;
        let detail = match context.phone().read_session(&context_id).await {
            Ok(detail) => detail,
            Err(error) => return Ok(Err(context.fault(&error))),
        };
        let conversation = Self::build(
            context,
            detail.summary.agent,
            Some(context_id.clone()),
            Phase::Loading,
        );
        conversation.follow(context_id);
        Ok(Ok(conversation))
    }

    fn build(
        context: &ClientContext,
        agent: AgentName,
        context_id: Option<ContextId>,
        phase: Phase,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                cell: StateCell::new(ConversationState {
                    phase,
                    agent,
                    context_id,
                    events: Vec::new(),
                    cursor: None,
                    messages: Vec::new(),
                    tools: Vec::new(),
                    stream: StreamPhase::Idle,
                    composer: Composer::default(),
                    sent: Vec::new(),
                    sending: false,
                    send_fault: None,
                }),
                context: context.clone(),
                follower: Mutex::new(None),
            }),
        }
    }

    #[must_use]
    pub fn state(&self) -> ConversationState {
        self.inner.cell.get()
    }

    #[must_use]
    pub fn cell(&self) -> &StateCell<ConversationState> {
        &self.inner.cell
    }

    pub async fn act(&self, action: ConversationAction) {
        if self.inner.context.is_revoked() {
            return self
                .inner
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            ConversationAction::Edit(text) => self.inner.cell.update(|state| {
                if text.is_empty() {
                    state.composer.dictated = false;
                }
                state.composer.text = text;
            }),
            ConversationAction::Dictated(text) => self.inner.cell.update(|state| {
                state.composer.text.push_str(&text);
                state.composer.dictated = true;
            }),
            ConversationAction::Attach(spec) => self.attach(spec).await,
            ConversationAction::Detach { index } => self.inner.cell.update(|state| {
                if index < state.composer.attachments.len() {
                    state.composer.attachments.remove(index);
                }
            }),
            ConversationAction::Send => self.send().await,
        }
    }
}
