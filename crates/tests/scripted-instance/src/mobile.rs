//! The fixtures and in-memory stores behind the routes a phone calls:
//! sessions and their scripted event logs, approvals, schedules, documents
//! and their comments, the notifications feed, push tokens, agents,
//! attachment uploads, the Android package, and the recording push stub
//! that stands in for both push providers.
//!
//! Every value held is a contract type from `systemprompt_models`; the
//! fixtures only say which of them the instance starts with and how a
//! session's stream behaves. Each fixture deserialises, so a whole phone
//! script loads from one file ([`crate::PhoneScript`]).

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{
    CallId, ContextId, DeviceId, DocumentUploadId, NotificationId, ScheduledJobId, UserId,
};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::documents::client::{
    DriveComment, DriveDetail, DriveFolder, DriveOutline, DrivePerson, DriveUpload,
};
use systemprompt_models::notifications::{Notification, PushPayload, PushProvider, PushToken};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ApprovalView, ClientControl, ScheduleSummary, SessionCursor,
    SessionEvent, SessionSummary, TurnIndex,
};

/// One event of a scripted session log and the turn it belongs to.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptedEvent {
    #[serde(default)]
    pub turn: TurnIndex,
    pub event: AgUiEvent,
}

/// A session the instance holds, and the log its stream serves.
///
/// The log's events are numbered from zero in the order given, as the
/// contract numbers a session log. With `drop_after` the first connection
/// closes after that many events, mid reply, and every later connection
/// resumes after its `Last-Event-ID`; with `reconnect_delay_ms` as well,
/// each later connection waits that long before it answers, so a client is
/// seen reconnecting. With `hold_open` a connection that has
/// served the whole log stays open, as a foreground stream does; otherwise it
/// ends after the last event. A session whose summary is finished or
/// released (`completed`, `failed`, `cancelled` or `released`) then ends
/// with the `end` frame a real instance sends; a running one just closes,
/// which a client reads as a drop.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionScript {
    pub summary: SessionSummary,
    #[serde(default)]
    pub events: Vec<ScriptedEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop_after: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconnect_delay_ms: Option<u64>,
    #[serde(default)]
    pub hold_open: bool,
}

impl SessionScript {
    pub const fn new(summary: SessionSummary) -> Self {
        Self {
            summary,
            events: Vec::new(),
            drop_after: None,
            reconnect_delay_ms: None,
            hold_open: false,
        }
    }

    pub fn event(mut self, turn: TurnIndex, event: AgUiEvent) -> Self {
        self.events.push(ScriptedEvent { turn, event });
        self
    }

    pub const fn drop_after(mut self, events: usize) -> Self {
        self.drop_after = Some(events);
        self
    }

    pub const fn reconnect_delay_ms(mut self, millis: u64) -> Self {
        self.reconnect_delay_ms = Some(millis);
        self
    }

    pub const fn hold_open(mut self) -> Self {
        self.hold_open = true;
        self
    }

    pub(crate) fn log(&self) -> Vec<SessionEvent> {
        (0_u64..)
            .zip(&self.events)
            .map(|(seq, scripted)| SessionEvent {
                seq: SessionCursor(seq),
                turn: scripted.turn,
                event: scripted.event.clone(),
            })
            .collect()
    }
}

/// Where a scripted approval starts: waiting for its owner, or already
/// decided on another client with the outcome a later decision receives.
///
/// Two pending states script a decision that fails, so a client can test
/// each failure: `refused_by_policy` answers an allow (once or for the
/// session) with the `403` and `approval_policy_denied` key the instance's
/// governance gives, and records a deny as usual; `decision_drops` breaks
/// the connection of every decision mid-answer, a transport fault. Both are
/// listed and read as pending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ApprovalScript {
    Pending {
        view: ApprovalView,
    },
    RefusedByPolicy {
        view: ApprovalView,
    },
    DecisionDrops {
        view: ApprovalView,
    },
    DecidedElsewhere {
        view: ApprovalView,
        outcome: ApprovalOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decided_by: Option<UserId>,
        decided_at: DateTime<Utc>,
    },
}

impl ApprovalScript {
    pub const fn pending(view: ApprovalView) -> Self {
        Self::Pending { view }
    }

    pub const fn refused_by_policy(view: ApprovalView) -> Self {
        Self::RefusedByPolicy { view }
    }

    pub const fn decision_drops(view: ApprovalView) -> Self {
        Self::DecisionDrops { view }
    }

    pub(crate) const fn is_waiting(&self) -> bool {
        !matches!(self, Self::DecidedElsewhere { .. })
    }

    pub(crate) const fn view(&self) -> &ApprovalView {
        match self {
            Self::Pending { view }
            | Self::RefusedByPolicy { view }
            | Self::DecisionDrops { view }
            | Self::DecidedElsewhere { view, .. } => view,
        }
    }
}

/// A document the instance holds for the document routes: what a read of
/// it answers, the comments already on it, and the outline its body read
/// answers. The listing lists it under the same id, in the folder its
/// detail names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentScript {
    pub detail: DriveDetail,
    #[serde(default)]
    pub comments: Vec<DriveComment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<DriveOutline>,
}

impl DocumentScript {
    pub const fn new(detail: DriveDetail) -> Self {
        Self {
            detail,
            comments: Vec::new(),
            outline: None,
        }
    }

    pub fn comment(mut self, comment: DriveComment) -> Self {
        self.comments.push(comment);
        self
    }

    pub fn outline(mut self, outline: DriveOutline) -> Self {
        self.outline = Some(outline);
        self
    }
}

/// The Android app the instance serves on its download route, and the
/// version the release feed names it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AndroidPackage {
    pub version: String,
    pub bytes: Vec<u8>,
}

/// A decision a client sent, as the instance received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedDecision {
    pub call_id: CallId,
    pub decision: ApprovalDecision,
}

/// A control command a client sent to a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedControl {
    pub context_id: ContextId,
    pub command: ClientControl,
}

/// The live push token of one device, keyed by its enrolment fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivePushToken {
    pub device_id: DeviceId,
    pub provider: PushProvider,
    pub token: PushToken,
    pub registered_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MobileStore {
    pub(crate) sessions: BTreeMap<String, HeldSession>,
    pub(crate) approvals: BTreeMap<String, ApprovalScript>,
    pub(crate) decisions: Vec<ReceivedDecision>,
    pub(crate) controls: Vec<RecordedControl>,
    pub(crate) schedules: BTreeMap<ScheduledJobId, ScheduleSummary>,
    pub(crate) schedule_prompts: BTreeMap<ScheduledJobId, String>,
    pub(crate) documents: BTreeMap<String, DocumentScript>,
    pub(crate) trashed: BTreeMap<String, DocumentScript>,
    pub(crate) document_bytes: BTreeMap<String, Vec<u8>>,
    pub(crate) document_folders: Vec<DriveFolder>,
    pub(crate) people: Vec<DrivePerson>,
    pub(crate) refuse_mark_read: bool,
    pub(crate) refuse_push_registration: bool,
    pub(crate) notifications: Vec<Notification>,
    pub(crate) seen: Vec<NotificationId>,
    pub(crate) push_tokens: BTreeMap<String, LivePushToken>,
    pub(crate) pushes: Vec<PushPayload>,
    pub(crate) agents: Vec<AgentCard>,
    pub(crate) uploads: BTreeMap<DocumentUploadId, DriveUpload>,
    pub(crate) upload_parts: BTreeMap<(DocumentUploadId, u32), Vec<u8>>,
}

#[derive(Debug, Clone)]
pub(crate) struct HeldSession {
    pub(crate) script: SessionScript,
    pub(crate) connections: usize,
    pub(crate) delivered: bool,
}

impl MobileStore {
    pub(crate) fn hold(&mut self, script: SessionScript) {
        let delivered = script.events.is_empty();
        self.sessions.insert(
            script.summary.context_id.as_str().to_owned(),
            HeldSession {
                script,
                connections: 0,
                delivered,
            },
        );
    }

    pub(crate) fn hold_approval(&mut self, approval: ApprovalScript) {
        self.approvals
            .insert(approval.view().call_id.as_str().to_owned(), approval);
    }

    pub(crate) fn hold_document(&mut self, document: DocumentScript) {
        self.documents
            .insert(document.detail.document.id.as_str().to_owned(), document);
    }
}
