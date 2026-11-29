//! The conversation's state as binding records: the composer with each
//! attachment's upload progress, the transcript, the held calls and why the
//! last send or stop did nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_harness::client::chat::{
    AttachmentSpec, AttachmentState, ChatMessage, Composer, ConversationState, HeldCall, SendFault,
    SentMessage, ToolActivity, TranscriptEntry,
};
use systemprompt_identifiers::{AgentName, ContextId, DocumentUploadId};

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

/// Why the last send sent nothing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChatSendFault {
    Empty,
    AttachmentsUploading,
    AttachmentsRefused,
    AttachmentsAfterStart,
    Refused { fault: FeatureFault },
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
        }),
        stopping: state.stopping,
        stopped: state.stopped,
        control_fault: state.control_fault.as_ref().map(features::fault),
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
