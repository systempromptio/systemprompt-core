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
use systemprompt_client::PhoneError;
use systemprompt_identifiers::{AgentName, AiToolCallId, ContextId, MessageId};
use systemprompt_models::agui::{AgUiEvent, MessageRole};
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::documents::client::OpenUploadRequest;
use systemprompt_models::sessions::{
    ClientControl, SessionCursor, StartRemoteSessionRequest, WorkspaceSource,
};

use crate::client::chat::composer::{Attachment, AttachmentSpec, AttachmentState, Composer};
use crate::client::core::{
    ClientContext, Fault, Follower, NotAdmitted, ObservedEvent, Phase, StateCell, StreamPhase,
    follow,
};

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
    /// The arguments as the instance served them, redacted.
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
    /// Nothing to send.
    Empty,
    /// An attachment is still being opened.
    AttachmentsOpening,
    /// Attachments go with the first message only: a running session has
    /// its workspace already.
    AttachmentsAfterStart,
    Refused(Fault),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConversationState {
    pub phase: Phase,
    pub agent: AgentName,
    /// The session the conversation runs in, once started.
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
    /// The composer's text, as the user edited it.
    Edit(String),
    /// Text the platform's recogniser produced, appended to the composer.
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
    /// A new conversation with `agent`; nothing is sent until the first
    /// message.
    pub fn start(context: &ClientContext, agent: AgentName) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Chat)?;
        Ok(Self::build(context, agent, None, Phase::Empty))
    }

    /// Continues the conversation held in `context_id`.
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

    async fn attach(&self, spec: AttachmentSpec) {
        let started = self.state().context_id.is_some();
        let index = {
            let mut index = 0;
            self.inner.cell.update(|state| {
                index = state.composer.attachments.len();
                state.composer.attachments.push(Attachment {
                    spec: spec.clone(),
                    state: AttachmentState::Opening,
                });
                state.send_fault = started.then_some(SendFault::AttachmentsAfterStart);
            });
            index
        };
        let context = &self.inner.context;
        let request = OpenUploadRequest {
            name: spec.name,
            mime: spec.mime,
            size: spec.size,
            sha256: spec.sha256,
        };
        let opened = context
            .phone()
            .open_attachment_upload(context.attachment_limits(), &request)
            .await;
        let outcome = match opened {
            Ok(upload) => AttachmentState::Opened {
                upload_id: upload.upload_id,
            },
            Err(PhoneError::LimitRefused(limit)) => AttachmentState::Refused(limit),
            Err(error) => AttachmentState::Failed(context.fault(&error)),
        };
        self.inner.cell.update(|state| {
            if let Some(attachment) = state.composer.attachments.get_mut(index) {
                attachment.state = outcome;
            }
        });
    }

    async fn send(&self) {
        let mut claimed: Option<Composer> = None;
        self.inner.cell.update(|state| {
            if state.sending {
                return;
            }
            let composer = &state.composer;
            let fault = if composer.opening() {
                Some(SendFault::AttachmentsOpening)
            } else if state.context_id.is_some() && !composer.attachments.is_empty() {
                Some(SendFault::AttachmentsAfterStart)
            } else if composer.text.trim().is_empty() && composer.upload_ids().is_empty() {
                Some(SendFault::Empty)
            } else {
                None
            };
            state.send_fault = fault;
            if state.send_fault.is_none() {
                state.sending = true;
                state.phase = Phase::Waiting;
                claimed = Some(state.composer.clone());
            }
        });
        let Some(composer) = claimed else {
            return;
        };
        let state = self.state();
        let context = &self.inner.context;
        let outcome = match &state.context_id {
            Some(context_id) => context
                .phone()
                .control_session(
                    context_id,
                    ClientControl::Steer {
                        text: composer.text.clone(),
                    },
                )
                .await
                .map(|()| None),
            None => {
                let upload_ids = composer.upload_ids();
                let workspace = if upload_ids.is_empty() {
                    WorkspaceSource::None
                } else {
                    WorkspaceSource::UploadedBundle {
                        upload_ids: upload_ids
                            .iter()
                            .map(|id| id.as_str().to_owned())
                            .collect(),
                    }
                };
                context
                    .phone()
                    .start_remote_session(&StartRemoteSessionRequest {
                        agent: state.agent.clone(),
                        prompt: composer.text.clone(),
                        workspace,
                    })
                    .await
                    .map(|started| Some(started.context_id))
            },
        };
        let now = context.now();
        match outcome {
            Ok(started) => {
                self.inner.cell.update(|state| {
                    state.sending = false;
                    state.sent.push(SentMessage {
                        text: composer.text.clone(),
                        attachments: composer
                            .attachments
                            .iter()
                            .map(|attachment| attachment.spec.clone())
                            .collect(),
                        at: now,
                    });
                    state.composer = Composer::default();
                    if let Some(context_id) = &started {
                        state.context_id = Some(context_id.clone());
                    }
                    state.phase = Phase::Content;
                });
                if let Some(context_id) = started {
                    self.follow(context_id);
                }
            },
            Err(error) => {
                let fault = context.fault(&error);
                self.inner.cell.update(|state| {
                    state.sending = false;
                    state.send_fault = Some(SendFault::Refused(fault));
                    state.phase = Phase::loaded(!state.events.is_empty() || !state.sent.is_empty());
                });
            },
        }
    }

    fn follow(&self, context_id: ContextId) {
        let cell = self.inner.cell.clone();
        let follower = follow(self.inner.context.clone(), context_id, None, move |update| {
            cell.update(|state| {
                state.stream = StreamPhase::after(&update);
                if let crate::client::core::FollowUpdate::Event(event) = &update {
                    absorb(state, event);
                }
                if state.phase == Phase::Loading && state.stream != StreamPhase::Connecting {
                    state.phase = Phase::loaded(!state.events.is_empty());
                }
            });
        });
        *self.inner.follower.lock() = Some(follower);
    }
}

fn absorb(state: &mut ConversationState, event: &ObservedEvent) {
    if state.cursor.is_some_and(|last| event.seq <= last) {
        return;
    }
    state.cursor = Some(event.seq);
    state.events.push(event.clone());
    state.phase = Phase::Content;
    match event.agui() {
        AgUiEvent::TextMessageStart { payload, .. } => state.messages.push(ChatMessage {
            message_id: payload.message_id.clone(),
            role: payload.role,
            text: String::new(),
            complete: false,
        }),
        AgUiEvent::TextMessageContent { payload, .. } => {
            if let Some(message) = message(state, &payload.message_id) {
                message.text.push_str(&payload.delta);
            }
        },
        AgUiEvent::TextMessageEnd { payload, .. } => {
            if let Some(message) = message(state, &payload.message_id) {
                message.complete = true;
            }
        },
        AgUiEvent::ToolCallStart { payload, .. } => state.tools.push(ToolActivity {
            tool_call_id: payload.tool_call_id.clone(),
            name: payload.tool_call_name.clone(),
            arguments: String::new(),
            finished: false,
            has_result: false,
        }),
        AgUiEvent::ToolCallArgs { payload, .. } => {
            if let Some(tool) = tool(state, &payload.tool_call_id) {
                tool.arguments.push_str(&payload.delta);
            }
        },
        AgUiEvent::ToolCallEnd { payload, .. } => {
            if let Some(tool) = tool(state, &payload.tool_call_id) {
                tool.finished = true;
            }
        },
        AgUiEvent::ToolCallResult { payload, .. } => {
            if let Some(tool) = tool(state, &payload.tool_call_id) {
                tool.has_result = true;
            }
        },
        _ => {},
    }
}

fn message<'a>(state: &'a mut ConversationState, id: &MessageId) -> Option<&'a mut ChatMessage> {
    state
        .messages
        .iter_mut()
        .rev()
        .find(|message| message.message_id == *id)
}

fn tool<'a>(state: &'a mut ConversationState, id: &AiToolCallId) -> Option<&'a mut ToolActivity> {
    state.tools.iter_mut().rev().find(|tool| tool.tool_call_id == *id)
}
