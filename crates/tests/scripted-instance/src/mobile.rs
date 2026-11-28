//! The fixtures and in-memory stores behind the routes a phone calls:
//! sessions and their scripted event logs, approvals, schedules, the
//! notifications feed, push tokens, agents and attachment uploads, and the
//! recording push stub that stands in for both push providers.
//!
//! Every value held is a contract type from `systemprompt_models`; the
//! fixtures only say which of them the instance starts with and how a
//! session's stream behaves.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{
    CallId, ContextId, DeviceId, DocumentUploadId, ScheduledJobId, UserId,
};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::documents::client::DriveUpload;
use systemprompt_models::notifications::{Notification, PushPayload, PushProvider, PushToken};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ApprovalView, ControlCommand, ScheduleSummary,
    SessionCursor, SessionEvent, SessionSummary, TurnIndex,
};

/// A session the instance holds, and the log its stream serves.
///
/// The log's events are numbered from one in the order given. With
/// `drop_after` the first connection closes after that many events, mid
/// reply, and every later connection resumes from its `Last-Event-ID`. With
/// `hold_open` a connection that has served the whole log stays open, as a
/// foreground stream does; otherwise it ends after the last event.
#[derive(Debug, Clone)]
pub struct SessionScript {
    pub summary: SessionSummary,
    pub events: Vec<(TurnIndex, AgUiEvent)>,
    pub drop_after: Option<usize>,
    pub hold_open: bool,
}

impl SessionScript {
    pub fn new(summary: SessionSummary) -> Self {
        Self {
            summary,
            events: Vec::new(),
            drop_after: None,
            hold_open: false,
        }
    }

    pub fn event(mut self, turn: TurnIndex, event: AgUiEvent) -> Self {
        self.events.push((turn, event));
        self
    }

    pub fn drop_after(mut self, events: usize) -> Self {
        self.drop_after = Some(events);
        self
    }

    pub fn hold_open(mut self) -> Self {
        self.hold_open = true;
        self
    }

    pub(crate) fn log(&self) -> Vec<SessionEvent> {
        (1_u64..)
            .zip(&self.events)
            .map(|(seq, (turn, event))| SessionEvent {
                seq: SessionCursor(seq),
                turn: *turn,
                event: event.clone(),
            })
            .collect()
    }
}

/// Where a scripted approval starts: waiting for its owner, or already
/// decided on another client with the outcome a later decision receives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalScript {
    Pending(ApprovalView),
    DecidedElsewhere {
        view: ApprovalView,
        outcome: ApprovalOutcome,
        decided_by: Option<UserId>,
        decided_at: DateTime<Utc>,
    },
}

impl ApprovalScript {
    pub(crate) fn view(&self) -> &ApprovalView {
        match self {
            Self::Pending(view) | Self::DecidedElsewhere { view, .. } => view,
        }
    }
}

/// A decision a client sent, as the instance received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedDecision {
    pub call_id: CallId,
    pub decision: ApprovalDecision,
}

/// A control command a client sent to a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedControl {
    pub context_id: ContextId,
    pub command: ControlCommand,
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
    pub(crate) decisions: Vec<RecordedDecision>,
    pub(crate) controls: Vec<RecordedControl>,
    pub(crate) schedules: BTreeMap<ScheduledJobId, ScheduleSummary>,
    pub(crate) notifications: Vec<Notification>,
    pub(crate) push_tokens: BTreeMap<String, LivePushToken>,
    pub(crate) pushes: Vec<PushPayload>,
    pub(crate) agents: Vec<AgentCard>,
    pub(crate) uploads: BTreeMap<DocumentUploadId, (DriveUpload, Vec<u8>)>,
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
}
