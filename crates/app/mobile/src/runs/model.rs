//! The session and schedule contract types the runs slice reports and
//! accepts, as binding types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_harness::client::runs::RunFilter;

use crate::error::MobileError;
use systemprompt_identifiers::{AgentName, ContextId, MessageId, ModelId, ScheduledJobId};
use systemprompt_models::ai::{ApprovalStance, EffortLevel};
use systemprompt_models::sessions::{
    CreateScheduleRequest, ExecutionMode, ModeAvailability, ModeUnavailable, RemoteIsolation,
    RepositoryCheckout, ResourceRef, ScheduleCadence, ScheduleDetail, SchedulePauseReason,
    ScheduleState, ScheduleSummary, SessionOrigin, SessionProvenance, SessionState, SessionSummary,
    StartRemoteSessionRequest, StartRemoteSessionResponse, WorkspaceSource,
};

uniffi::custom_type!(EffortLevel, String, {
    remote,
    try_lift: |name| Ok(EffortLevel::new(name)),
    lower: |level| level.as_str().to_owned(),
});

#[uniffi::remote(Enum)]
pub enum ApprovalStance {
    Ask,
    Allow,
}

#[uniffi::remote(Record)]
pub struct ResourceRef {
    pub kind: String,
    pub id: String,
    pub title: Option<String>,
}

#[uniffi::remote(Enum)]
pub enum SessionState {
    Running,
    AwaitingApproval,
    Idle,
    Offline,
    Completed,
    Failed,
    Cancelled,
    Released,
}

#[uniffi::remote(Record)]
pub struct SessionSummary {
    pub context_id: ContextId,
    pub title: String,
    pub agent: AgentName,
    pub mode: ExecutionMode,
    pub provenance: SessionProvenance,
    pub state: SessionState,
    pub pending_approvals: u32,
    pub archived: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[uniffi::remote(Record)]
pub struct RunFilter {
    pub states: Vec<SessionState>,
    pub modes: Vec<ExecutionMode>,
    pub schedule: Option<ScheduledJobId>,
    pub origin: Option<SessionOrigin>,
}

#[uniffi::remote(Enum)]
pub enum SessionOrigin {
    Conversation,
    Schedule,
}

#[uniffi::remote(Record)]
pub struct RepositoryCheckout {
    pub repository: String,
    pub git_ref: String,
}

#[uniffi::remote(Enum)]
pub enum WorkspaceSource {
    None,
    RepositoryCheckout(RepositoryCheckout),
    UploadedBundle { upload_ids: Vec<String> },
}

#[uniffi::remote(Record)]
pub struct StartRemoteSessionRequest {
    pub message_id: MessageId,
    pub agent: Option<AgentName>,
    pub resume_agent: Option<AgentName>,
    pub prompt: String,
    pub workspace: WorkspaceSource,
    pub context: Vec<ResourceRef>,
    pub model: Option<ModelId>,
    pub effort: Option<EffortLevel>,
    pub approval: Option<ApprovalStance>,
    pub activate: Vec<String>,
}

#[uniffi::remote(Enum)]
pub enum RemoteIsolation {
    Sandbox,
    Container,
    MicroVm,
}

#[uniffi::remote(Record)]
pub struct StartRemoteSessionResponse {
    pub context_id: ContextId,
    pub mode: ExecutionMode,
    pub isolation: RemoteIsolation,
}

#[uniffi::remote(Record)]
pub struct ScheduleCadence {
    pub cron: String,
    pub time_zone: Option<String>,
}

#[uniffi::remote(Record)]
pub struct CreateScheduleRequest {
    pub name: String,
    pub agent: AgentName,
    pub prompt: String,
    pub workspace: WorkspaceSource,
    pub cadence: Option<ScheduleCadence>,
    pub model: Option<ModelId>,
}

#[uniffi::remote(Enum)]
pub enum ModeUnavailable {
    NotOnThisSurface,
    NotEnabledOnThisInstance,
    NoSandboxBackend,
    DisabledByInstance,
    DisabledByAdministrator,
}

#[uniffi::remote(Enum)]
pub enum ModeAvailability {
    Available,
    Unavailable { reason: ModeUnavailable },
}

#[uniffi::remote(Enum)]
pub enum SchedulePauseReason {
    ByOwner,
    RepeatedFailure,
    AgentNotPermitted,
}

#[uniffi::remote(Enum)]
pub enum ScheduleState {
    Active,
    Paused { reason: SchedulePauseReason },
}

#[uniffi::remote(Record)]
pub struct ScheduleSummary {
    pub id: ScheduledJobId,
    pub name: String,
    pub agent: AgentName,
    pub workspace: WorkspaceSource,
    pub cadence: Option<ScheduleCadence>,
    pub model: Option<ModelId>,
    pub state: ScheduleState,
    pub next_fire_at: Option<DateTime<Utc>>,
    pub last_fired_at: Option<DateTime<Utc>>,
    pub consecutive_failures: u32,
    pub created_at: DateTime<Utc>,
}

#[uniffi::remote(Record)]
pub struct ScheduleDetail {
    pub summary: ScheduleSummary,
    pub prompt: String,
}

pub(crate) fn without_credentials(workspace: &WorkspaceSource) -> Result<(), MobileError> {
    let WorkspaceSource::RepositoryCheckout(checkout) = workspace else {
        return Ok(());
    };
    match url::Url::parse(checkout.repository.trim()) {
        Ok(address) if !address.username().is_empty() || address.password().is_some() => {
            Err(MobileError::InvalidAddress)
        },
        Ok(_) | Err(_) => Ok(()),
    }
}
