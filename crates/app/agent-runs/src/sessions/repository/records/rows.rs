//! The `session_records` row shapes: a record to create, a row as read, a
//! record locked for update and the filter a page is listed by.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{
    AgentName, ContextId, DeviceId, InstanceId, ModelId, ScheduledJobId, UserId,
};
use systemprompt_models::ai::EffortLevel;

/// A session record to create.
#[derive(Debug, Clone, Copy)]
pub struct NewSessionRecord<'a> {
    pub context_id: &'a ContextId,
    pub user_id: &'a UserId,
    pub agent: &'a AgentName,
    pub mode: &'a str,
    pub provenance: &'a str,
    pub device_id: Option<&'a DeviceId>,
    pub isolation: Option<&'a str>,
    // JSON: the session's `WorkspaceSource`, stored as written.
    pub workspace: &'a serde_json::Value,
    pub node_id: Option<&'a InstanceId>,
    pub schedule_id: Option<&'a ScheduledJobId>,
    pub model: Option<&'a ModelId>,
    pub effort: Option<&'a EffortLevel>,
}

/// A session record with its list fields, as stored.
#[derive(Debug, Clone)]
pub struct SessionRow {
    pub context_id: ContextId,
    pub user_id: UserId,
    pub agent_name: AgentName,
    pub mode: String,
    pub provenance: String,
    pub device_id: Option<DeviceId>,
    pub schedule_id: Option<ScheduledJobId>,
    pub state: String,
    pub title: String,
    pub pending_approvals: i64,
    pub device_offline: bool,
    pub archived: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The ownership and addressing of a session, read under its row lock;
/// `parent_context_id` names the session whose sub-task started it.
#[derive(Debug, Clone)]
pub struct LockedRecord {
    pub user_id: UserId,
    pub provenance: String,
    pub device_id: Option<DeviceId>,
    pub state: String,
    pub node_id: Option<InstanceId>,
    pub parent_context_id: Option<ContextId>,
}

/// The list filters as stored text, and the keyset position to continue
/// after.
#[derive(Debug, Clone, Copy)]
pub struct ListFilter<'a> {
    pub states: &'a [String],
    pub modes: &'a [String],
    pub archived: bool,
    pub after: Option<(DateTime<Utc>, &'a str)>,
    pub limit: i64,
    pub schedule: Option<&'a ScheduledJobId>,
    pub origin: Option<&'a str>,
}
