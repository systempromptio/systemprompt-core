//! The approval contract types the approvals slice reports and accepts, as
//! binding types. A held call's `summary` is the instance's redaction of
//! its input; the raw arguments never reach the phone, except a held
//! settings proposal, shown to its owner as `proposal`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::approvals::{DecidedApproval, Recording};
use systemprompt_identifiers::{AgentName, CallId, ContextId, McpServerId, McpToolName, UserId};
use systemprompt_models::sessions::{
    AbsolutePath, ApprovalDecision, ApprovalOutcome, ApprovalSession, ApprovalView, ExecutionMode,
    HeldTarget, KindSwitch, NetworkDestination, PathAccess, PolicyWidening,
    ProposedApprovalDefault, SessionProvenance, SettingsProposal, TopicFollow,
};

uniffi::custom_type!(AbsolutePath, String, {
    remote,
    try_lift: |path| Ok(AbsolutePath::try_new(PathBuf::from(path))?),
    lower: |path| path.as_path().to_string_lossy().into_owned(),
});

#[uniffi::remote(Enum)]
pub enum PathAccess {
    Read,
    Write,
}

#[uniffi::remote(Record)]
pub struct NetworkDestination {
    pub host: String,
    pub port: u16,
}

#[uniffi::remote(Enum)]
pub enum PolicyWidening {
    Path {
        path: AbsolutePath,
        access: PathAccess,
    },
    Destination(NetworkDestination),
}

#[uniffi::remote(Record)]
pub struct HeldTarget {
    pub server: McpServerId,
    pub tool: McpToolName,
}

#[uniffi::remote(Record)]
pub struct ApprovalSession {
    pub context_id: ContextId,
    pub agent: AgentName,
    pub mode: ExecutionMode,
    pub provenance: SessionProvenance,
}

#[uniffi::remote(Record)]
pub struct KindSwitch {
    pub kind: String,
    pub on: bool,
}

#[uniffi::remote(Record)]
pub struct TopicFollow {
    pub topic: String,
    pub follow: bool,
}

#[uniffi::remote(Enum)]
pub enum ProposedApprovalDefault {
    AskEveryTime,
    FollowRules,
}

#[uniffi::remote(Record)]
pub struct SettingsProposal {
    pub notification_kinds: Vec<KindSwitch>,
    pub topics: Vec<TopicFollow>,
    pub approval_default: Option<ProposedApprovalDefault>,
    pub reason: String,
}

#[uniffi::remote(Record)]
pub struct ApprovalView {
    pub call_id: CallId,
    pub session: Option<ApprovalSession>,
    pub tool: String,
    pub target: Option<HeldTarget>,
    pub summary: String,
    pub input_hash: String,
    pub session_allow: bool,
    pub widening: Option<PolicyWidening>,
    pub rule: Option<String>,
    pub proposal: Option<SettingsProposal>,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[uniffi::remote(Enum)]
pub enum ApprovalDecision {
    Allow,
    AllowForSession,
    Deny { feedback: Option<String> },
}

#[uniffi::remote(Enum)]
pub enum ApprovalOutcome {
    Allowed,
    AllowedForSession,
    Denied { feedback: Option<String> },
    TimedOut,
}

#[uniffi::remote(Enum)]
pub enum Recording {
    Recorded,
    DecidedElsewhere,
    Expired,
    TimedOut,
}

#[uniffi::remote(Record)]
pub struct DecidedApproval {
    pub call_id: CallId,
    pub view: Option<ApprovalView>,
    pub recording: Recording,
    pub outcome: ApprovalOutcome,
    pub decided_by: Option<UserId>,
    pub decided_by_name: Option<String>,
    pub decided_at: DateTime<Utc>,
}
