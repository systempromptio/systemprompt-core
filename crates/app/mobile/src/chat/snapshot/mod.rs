//! The conversation's state as binding records: the composer with each
//! attachment's upload progress, the transcript, the held calls and why the
//! last send or stop did nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod records;

use systemprompt_harness::client::chat::{
    ArtifactRef, AttachmentSpec, AttachmentState, ChatMessage, Composer, ConversationState,
    DeskRequest, HeldCall, PendingQuestion, SendFault, SentMessage, ToolActivity, ToolOutput,
    TranscriptEntry,
};
use systemprompt_identifiers::{AgentName, ContextId, DocumentUploadId};
use systemprompt_models::sessions::WidenPolicyRequest;

pub use records::{
    ChatArtifact, ChatContextRef, ChatDeskRequest, ChatQuestion, ChatQuestionItem,
    ChatQuestionOption, ChatReasoning, ChatTodo, ChatToolOutput, ChatWidening,
};

use crate::error::Limit;
use crate::features::{self, FeatureFault, FeaturePhase, SessionEvent, StreamPhase};

/// Where one attachment's upload is.
///
/// `Uploading` has stored `sent_bytes` of `total_bytes`; only an `Uploaded`
/// one is sent. `Refused` names the limit it broke. A `Refused` or `Failed`
/// one blocks sending until it is detached.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AttachmentProgress {
    Opening,
    Uploading {
        upload_id: DocumentUploadId,
        sent_bytes: u64,
        total_bytes: u64,
    },
    Uploaded {
        upload_id: DocumentUploadId,
    },
    Refused {
        limit: Limit,
    },
    Failed {
        fault: FeatureFault,
    },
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

/// Why the last send did not go through: refused before anything was sent,
/// or the run it started ended in an error.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChatSendFault {
    Empty,
    AttachmentsUploading,
    AttachmentsRefused,
    AttachmentsAfterStart,
    Refused { fault: FeatureFault },
    RunFailed { message: String },
}

/// One item of the conversation in the order it happened: an index into
/// `sent`, `messages` or `tools` of the same snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TranscriptItem {
    Sent { index: u32 },
    Message { index: u32 },
    Tool { index: u32 },
}

/// The conversation's state. `held` are the session's calls waiting for a
/// decision, each opened in the approvals slice by its `call_id`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConversationSnapshot {
    pub phase: FeaturePhase,
    pub agent: AgentName,
    pub context_id: Option<ContextId>,
    pub events: Vec<SessionEvent>,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolActivity>,
    pub transcript: Vec<TranscriptItem>,
    pub held: Vec<HeldCall>,
    pub questions: Vec<ChatQuestion>,
    pub desk: Vec<ChatDeskRequest>,
    pub widening: Vec<ChatWidening>,
    pub todos: Vec<ChatTodo>,
    pub reasoning: Vec<ChatReasoning>,
    pub outputs: Vec<ChatToolOutput>,
    pub artifacts: Vec<ChatArtifact>,
    pub context: Vec<ChatContextRef>,
    pub stream: StreamPhase,
    pub composer: ComposerSnapshot,
    pub sent: Vec<SentMessage>,
    pub sending: bool,
    pub send_fault: Option<ChatSendFault>,
    pub stopping: bool,
    pub stopped: bool,
    pub control_fault: Option<FeatureFault>,
}

pub(super) fn snapshot(state: &ConversationState) -> ConversationSnapshot {
    ConversationSnapshot {
        phase: features::phase(&state.phase),
        agent: state.agent.clone(),
        context_id: state.context_id.clone(),
        events: features::events(&state.events),
        messages: state.messages.clone(),
        tools: state.tools.clone(),
        transcript: state.transcript.iter().map(item).collect(),
        held: state.held.clone(),
        questions: state.questions.iter().map(question).collect(),
        desk: state.desk.iter().map(desk).collect(),
        widening: state.widening.iter().filter_map(widening).collect(),
        todos: state
            .todos
            .iter()
            .map(|todo| ChatTodo {
                content: todo.content.clone(),
                status: todo.status.as_str().to_owned(),
                priority: todo.priority.as_str().to_owned(),
            })
            .collect(),
        reasoning: state
            .reasoning
            .iter()
            .map(|reasoning| ChatReasoning {
                part_id: reasoning.part_id.clone(),
                text: reasoning.text.clone(),
            })
            .collect(),
        outputs: state.outputs.iter().map(output).collect(),
        artifacts: state.artifacts.iter().map(artifact).collect(),
        context: state.context.iter().map(ChatContextRef::from).collect(),
        stream: features::stream_phase(&state.stream),
        composer: composer(&state.composer),
        sent: state.sent.clone(),
        sending: state.sending,
        send_fault: state.send_fault.as_ref().map(|refused| match refused {
            SendFault::Empty => ChatSendFault::Empty,
            SendFault::AttachmentsUploading => ChatSendFault::AttachmentsUploading,
            SendFault::AttachmentsRefused => ChatSendFault::AttachmentsRefused,
            SendFault::AttachmentsAfterStart => ChatSendFault::AttachmentsAfterStart,
            SendFault::Refused(fault) => ChatSendFault::Refused {
                fault: features::fault(fault),
            },
            SendFault::RunFailed { message } => ChatSendFault::RunFailed {
                message: message.clone(),
            },
        }),
        stopping: state.stopping,
        stopped: state.stopped,
        control_fault: state.control_fault.as_ref().map(features::fault),
    }
}

fn widening(request: &WidenPolicyRequest) -> Option<ChatWidening> {
    match serde_json::to_string(&request.widening) {
        Ok(widening_json) => Some(ChatWidening {
            call_id: request.call_id.clone(),
            widening_json,
        }),
        Err(error) => {
            tracing::warn!(call_id = request.call_id.as_str(), %error, "a widening request could not be encoded");
            None
        },
    }
}

fn question(asked: &PendingQuestion) -> ChatQuestion {
    ChatQuestion {
        question_id: asked.question_id.clone(),
        questions: asked
            .questions
            .iter()
            .map(|item| ChatQuestionItem {
                question: item.question.clone(),
                header: item.header.clone(),
                options: item
                    .options
                    .iter()
                    .map(|option| ChatQuestionOption {
                        label: option.label.clone(),
                        description: option.description.clone(),
                    })
                    .collect(),
                multiple: item.multiple,
                free_text: item.free_text,
            })
            .collect(),
    }
}

fn desk(request: &DeskRequest) -> ChatDeskRequest {
    ChatDeskRequest {
        request_id: request.request_id.clone(),
        summary: request.summary.clone(),
        request_json: request.request.to_string(),
    }
}

fn output(output: &ToolOutput) -> ChatToolOutput {
    ChatToolOutput {
        tool_call_id: output.tool_call_id.clone(),
        tool: output.tool.clone(),
        output: output.output.clone(),
        failed: output.failed,
    }
}

fn artifact(artifact: &ArtifactRef) -> ChatArtifact {
    ChatArtifact {
        artifact_id: artifact.artifact_id.clone(),
        kind: artifact.kind.clone(),
        title: artifact.title.clone(),
        version: artifact.version,
    }
}

fn index(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn item(entry: &TranscriptEntry) -> TranscriptItem {
    match *entry {
        TranscriptEntry::Sent { index: at } => TranscriptItem::Sent { index: index(at) },
        TranscriptEntry::Message { index: at } => TranscriptItem::Message { index: index(at) },
        TranscriptEntry::Tool { index: at } => TranscriptItem::Tool { index: index(at) },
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
                    AttachmentState::Uploading {
                        upload_id,
                        sent_bytes,
                    } => AttachmentProgress::Uploading {
                        upload_id: upload_id.clone(),
                        sent_bytes: *sent_bytes,
                        total_bytes: attachment.spec.size,
                    },
                    AttachmentState::Uploaded { upload_id, .. } => AttachmentProgress::Uploaded {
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
