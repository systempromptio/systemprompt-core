//! [`Conversation`]: one chat with an agent. Its stream is owned here: the
//! reply arrives as text deltas assembled into messages, and tool activity
//! with its (redacted) arguments, in log order with no duplicate and no gap
//! across a dropped connection, a background pause and a resume. A stream
//! that failed is resumed from its last cursor on
//! [`ConversationAction::Retry`].
//!
//! A new conversation starts a `Remote` session with the first message and
//! the uploaded attachments as its workspace; each later message steers the
//! running session, and [`ConversationAction::Stop`] cancels it. The context
//! set with [`ConversationAction::Context`] goes beside the next message;
//! the model set with [`ConversationAction::Model`] is the one the session's
//! start asks for (the instance trims it and refuses a blank one), and has
//! no effect once the session has started; the effort level set with
//! [`ConversationAction::Effort`] likewise goes on the start only, and so
//! does the approval stance set with [`ConversationAction::Approval`]
//! (`Allow` lets the session's tool calls go ahead without asking; none
//! leaves the session's, which asks). A conversation started with no agent
//! ([`Conversation::start_default`]) runs the instance's default agent;
//! the agent set with [`ConversationAction::Agent`] goes on the start and
//! on every later message while it is set, so a running session changes
//! agent (into the engine's `plan` agent and back) from its next message;
//! the agent set with [`ConversationAction::ResumeAgent`] goes beside it and
//! matters only while the agent is `plan`: it is the agent the session
//! continues as once the person accepts the plan;
//! a question, a permission request and a desk request are each answered
//! with their own action.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use parking_lot::Mutex;
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_identifiers::{AgentName, ContextId, ModelId, PhoneFeatureId};
use systemprompt_models::ai::{ApprovalStance, EffortLevel};
use systemprompt_models::session::Todo;
use systemprompt_models::sessions::{
    ClientControl, DeskDecision, RemoteReply, ResourceRef, SessionCursor, SessionReferences,
    WidenPolicyRequest,
};

use crate::client::chat::composer::{AttachmentFile, Composer};
use crate::client::core::{
    ClientContext, Fault, Follower, NotAdmitted, ObservedEvent, Phase, StateCell, StreamPhase,
    features,
};

mod control;
mod custom;
mod events;
mod model;
mod send;
mod snapshot;
mod upload;

pub use events::MAX_KEPT_EVENTS;
pub use model::{
    ArtifactRef, ChatMessage, DeskRequest, HeldCall, PendingQuestion, Reasoning, SendFault,
    SentMessage, Subtask, ToolActivity, ToolOutput, TranscriptEntry,
};

#[derive(Debug, Clone, PartialEq)]
pub struct ConversationState {
    pub phase: Phase,
    pub agent: Option<AgentName>,
    pub resume_agent: Option<AgentName>,
    pub context_id: Option<ContextId>,
    pub events: Vec<ObservedEvent>,
    pub cursor: Option<SessionCursor>,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolActivity>,
    pub subtasks: Vec<Subtask>,
    pub transcript: Vec<TranscriptEntry>,
    pub held: Vec<HeldCall>,
    pub questions: Vec<PendingQuestion>,
    pub desk: Vec<DeskRequest>,
    pub widening: Vec<WidenPolicyRequest>,
    pub todos: Vec<Todo>,
    pub reasoning: Vec<Reasoning>,
    pub outputs: Vec<ToolOutput>,
    pub artifacts: Vec<ArtifactRef>,
    pub references: SessionReferences,
    pub context: Vec<ResourceRef>,
    pub model: Option<ModelId>,
    pub effort: Option<EffortLevel>,
    pub approval: Option<ApprovalStance>,
    pub activate: Vec<String>,
    pub stream: StreamPhase,
    pub composer: Composer,
    pub sent: Vec<SentMessage>,
    pub sending: bool,
    pub send_fault: Option<SendFault>,
    pub stopping: bool,
    pub stopped: bool,
    pub control_fault: Option<Fault>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationAction {
    Edit(String),
    Dictated(String),
    Attach(AttachmentFile),
    Detach {
        index: usize,
    },
    Send,
    Stop,
    Retry,
    Context(Vec<ResourceRef>),
    Agent(Option<AgentName>),
    ResumeAgent(Option<AgentName>),
    Model(Option<ModelId>),
    Effort(Option<EffortLevel>),
    Approval(Option<ApprovalStance>),
    Activate(Vec<String>),
    Answer {
        question_id: QuestionId,
        answers: Vec<Vec<String>>,
    },
    Permit {
        permission_id: PermissionId,
        reply: RemoteReply,
    },
    Desk {
        request_id: String,
        decision: DeskDecision,
        text: String,
    },
}

impl ConversationState {
    #[must_use]
    pub fn new(agent: AgentName, context_id: Option<ContextId>, phase: Phase) -> Self {
        Self::blank(Some(agent), context_id, phase)
    }

    fn blank(agent: Option<AgentName>, context_id: Option<ContextId>, phase: Phase) -> Self {
        Self {
            phase,
            agent,
            resume_agent: None,
            context_id,
            events: Vec::new(),
            cursor: None,
            messages: Vec::new(),
            tools: Vec::new(),
            subtasks: Vec::new(),
            transcript: Vec::new(),
            held: Vec::new(),
            questions: Vec::new(),
            desk: Vec::new(),
            widening: Vec::new(),
            todos: Vec::new(),
            reasoning: Vec::new(),
            outputs: Vec::new(),
            artifacts: Vec::new(),
            references: SessionReferences::default(),
            context: Vec::new(),
            model: None,
            effort: None,
            approval: None,
            activate: Vec::new(),
            stream: StreamPhase::Idle,
            composer: Composer::default(),
            sent: Vec::new(),
            sending: false,
            send_fault: None,
            stopping: false,
            stopped: false,
            control_fault: None,
        }
    }

    pub fn absorb(&mut self, event: &ObservedEvent) {
        events::absorb(self, event);
    }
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
    attachments: AtomicU64,
}

impl Conversation {
    pub fn start(context: &ClientContext, agent: AgentName) -> Result<Self, NotAdmitted> {
        context.require(&PhoneFeatureId::new(features::CHAT))?;
        Ok(Self::build(context, Some(agent), None, Phase::Empty))
    }

    pub fn start_default(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(&PhoneFeatureId::new(features::CHAT))?;
        Ok(Self::build(context, None, None, Phase::Empty))
    }

    pub async fn open(
        context: &ClientContext,
        context_id: ContextId,
    ) -> Result<Result<Self, Fault>, NotAdmitted> {
        context.require(&PhoneFeatureId::new(features::CHAT))?;
        let detail = match context.phone().read_session(&context_id).await {
            Ok(detail) => detail,
            Err(error) => return Ok(Err(context.fault(&error))),
        };
        let conversation = Self::build(
            context,
            Some(detail.summary.agent),
            Some(context_id.clone()),
            Phase::Loading,
        );
        conversation.follow(context_id, None);
        Ok(Ok(conversation))
    }

    fn build(
        context: &ClientContext,
        agent: Option<AgentName>,
        context_id: Option<ContextId>,
        phase: Phase,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                cell: StateCell::new(ConversationState::blank(agent, context_id, phase)),
                context: context.clone(),
                follower: Mutex::new(None),
                attachments: AtomicU64::new(0),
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
                if state.composer.text != text {
                    state.composer.message_id = None;
                }
                state.composer.text = text;
            }),
            ConversationAction::Dictated(text) => {
                self.inner
                    .cell
                    .update(|state| state.composer.dictate(&text));
            },
            ConversationAction::Attach(file) => self.attach(file).await,
            ConversationAction::Detach { index } => self.inner.cell.update(|state| {
                if index < state.composer.attachments.len() {
                    state.composer.attachments.remove(index);
                }
            }),
            ConversationAction::Send => self.send().await,
            ConversationAction::Stop => self.stop().await,
            ConversationAction::Retry => self.retry().await,
            ConversationAction::Context(context) => {
                self.inner.cell.update(|state| state.context = context);
            },
            ConversationAction::Agent(agent) => {
                self.inner.cell.update(|state| state.agent = agent);
            },
            ConversationAction::ResumeAgent(agent) => {
                self.inner.cell.update(|state| state.resume_agent = agent);
            },
            ConversationAction::Model(model) => {
                self.inner.cell.update(|state| state.model = model);
            },
            ConversationAction::Effort(effort) => {
                self.inner.cell.update(|state| state.effort = effort);
            },
            ConversationAction::Approval(approval) => {
                self.inner.cell.update(|state| state.approval = approval);
            },
            ConversationAction::Activate(tools) => {
                self.inner.cell.update(|state| state.activate = tools);
            },
            ConversationAction::Answer {
                question_id,
                answers,
            } => {
                self.respond(ClientControl::Answer {
                    question_id,
                    answers,
                })
                .await;
            },
            ConversationAction::Permit {
                permission_id,
                reply,
            } => {
                self.respond(ClientControl::Permit {
                    permission_id,
                    reply,
                })
                .await;
            },
            ConversationAction::Desk {
                request_id,
                decision,
                text,
            } => {
                self.respond(ClientControl::Desk {
                    request_id,
                    decision,
                    text,
                })
                .await;
            },
        }
    }
}
