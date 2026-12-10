//! Wire types of a session: the execution mode it runs in, the record the
//! instance keeps of it, the control a client sends it, and the approvals
//! a person answers for it.
//!
//! A session is a context (`ContextId`) with a mode. Whatever the mode, the
//! instance holds its record: [`SessionProvenance`] says whether the instance
//! wrote it or a device reported it. Clients read one ordered, resumable log
//! of events in the AG-UI vocabulary ([`ClientSessionEvent`], the redacted
//! projection of the raw [`SessionEvent`] a device publishes); nothing
//! outside it is a second copy of a session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod agent_override;
mod approval;
mod artifact;
mod connection;
mod control;
mod control_conversion;
mod custom;
mod event;
mod mode;
mod path;
mod publish;
mod record;
mod reference;
mod remote;
mod reply;
mod role;
mod schedule;
mod settings_proposal;
mod snapshot;
mod step;
mod widen;

pub use agent_override::{AGENT_OVERRIDE_FILE, AgentOverrideSpec, NameScope};
pub use approval::{
    APPROVAL_POLICY_DENIED, ApprovalDecidedPayload, ApprovalDecision, ApprovalDecisionRequest,
    ApprovalDecisionResponse, ApprovalOutcome, ApprovalRequestedPayload, ApprovalSession,
    ApprovalView, DecisionRecording, PendingApprovals, SESSION_ALLOW_UNAVAILABLE, input_hash,
};
pub use artifact::{ARTIFACT_BODY_CAP_BYTES, ArtifactUpdatedPayload};
pub use connection::{
    CONNECTIONS_EVENT, ConnectionState, ConnectionStatus, MAX_CONNECTION_ERROR_BYTES,
    MAX_CONNECTIONS, SessionConnections,
};
pub use control::{
    ClientControl, ControlAccepted, ControlAck, ControlBatch, ControlEnvelope, ControlSendRequest,
    DeskDecision, DeviceControl, RecordedDecision, ResourceRef,
};
pub use custom::{
    ControlAppliedPayload, DeskRequestedPayload, DeskWithdrawnPayload, DevicePresencePayload,
    PermissionRepliedPayload, QuestionAnsweredPayload, QuestionAskedPayload, ReasoningPayload,
    SessionCustomEvent, SessionEventName, SessionOpenedPayload, TodosUpdatedPayload,
    ToolOutputPayload,
};
pub use event::{
    ArgumentRedaction, ClientEvent, ClientSessionEvent, SessionCursor, SessionEvent, TurnIndex,
};
pub use mode::{
    ClientSurface, EmptyModePolicy, ExecutionMode, InstanceModePolicy, ModeAvailability,
    ModeAvailabilityReport, ModeOffer, ModeUnavailable,
};
pub use path::{AbsolutePath, NotAbsolute};
pub use publish::{
    DeviceEngineIndex, DeviceEngineSession, EngineChanges, PublishAck, PublishBatch,
};
pub use record::{
    ENGINE_CHANGES_FILE, EngineChangedPayload, RenameSessionRequest, SessionDetail,
    SessionIsolation, SessionListQuery, SessionOrigin, SessionPage, SessionProvenance,
    SessionState, SessionSummary, SetSessionArchivedRequest,
};
pub use reference::{
    ARTIFACT_REFERENCE_KIND, MAX_DECLARED_REFERENCES, MAX_REFERENCE_ID_LEN, MAX_REFERENCE_KIND_LEN,
    MAX_REFERENCE_TITLE_LEN, REFERENCES_META_KEY, REFERENCES_STEP_KEY, ReferenceRelation,
    ReferencesRecordedPayload, SessionReference, SessionReferences,
};
pub use remote::{
    AGENT_NOT_AVAILABLE, REMOTE_NODE_AT_LIMIT, REMOTE_NOT_RUNNING, REMOTE_OTHER_NODE,
    REMOTE_STATE_LOST, REMOTE_USER_AT_LIMIT, ROLE_PURPOSE_PREFIX, RemoteIsolation,
    RepositoryCheckout, StartRemoteSessionRequest, StartRemoteSessionResponse, WorkspaceSource,
    is_role_purpose, role_context, role_purpose,
};
pub use reply::RemoteReply;
pub use role::{
    APPROVAL_REQUIRED, DriveWrite, ENGINE_SERVER, HELD_CALL_HEADER, HELD_CALL_META_KEY,
    HELD_WRITE_FAILED, HeldTarget, RemoteRoleControl, RemoteRoleLine, RemoteRoleOutcome,
};
pub use schedule::{
    CreateScheduleRequest, ScheduleCadence, ScheduleDetail, ScheduleListQuery, SchedulePage,
    SchedulePauseReason, ScheduleState, ScheduleSummary, SetSchedulePausedRequest,
    UpdateScheduleRequest,
};
pub use settings_proposal::{
    APPROVAL_DEFAULT_RULE_PREFIX, KIND_SWITCH_RULE_NAME_PREFIX, KindSwitch,
    MAX_PROPOSAL_REASON_CHARS, PROPOSE_SETTINGS_CHANGE, PartApplied, ProposalRefusal,
    ProposedApprovalDefault, RESERVED_HOLD_RULE_PREFIXES, SETTINGS_PROPOSAL_RULE_PREFIX,
    SettingsApplied, SettingsProposal, TopicFollow, is_reserved_hold_rule, kind_mute_rule,
    kind_switch_changes, kind_switch_rule_id, with_kind_switches,
};
pub use snapshot::SnapshotMarks;
pub use step::{StepFinishedPayload, StepUsage, SubtaskStartedPayload, ToolDeniedPayload};
pub use widen::{NetworkDestination, PathAccess, PolicyWidening, WidenPolicyRequest};
