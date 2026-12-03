//! How long the high-volume operational tables keep their rows.
//!
//! One place, on the profile, for every retention window the scheduler's
//! `database_cleanup` job enforces. Every field has a default, so a profile
//! that says nothing gets bounded tables; a profile that names a window gets
//! exactly that window. Days, never "forever": a table with no deletion
//! path is how a self-hosted instance ran out of memory rebuilding its
//! analytics baseline.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

/// Retention windows, in days, for the high-volume operational tables.
///
/// Each field names the table it bounds and rows older than the window are
/// deleted, with two exceptions worth knowing:
///
/// - `ai_request_messages_days` drops the stored messages and keeps the request
///   row; `None` follows `ai.history.retention_days` from the services
///   configuration instead.
/// - `ai_request_payload_raw_days` sets the raw request and response bodies on
///   `ai_request_payloads` to NULL rather than deleting the row; the excerpts,
///   hashes and sizes stay.
/// - `archived_users_days` is how long an archived user (status `deleted`,
///   `archived_at` set) stays restorable before `database_cleanup` purges the
///   account and its rows; an account under legal hold is never purged.
/// - `fingerprint_reputation_days` deletes a fingerprint's reputation row (with
///   its last IP address and user agent) once the fingerprint has not been seen
///   for the window.
/// - `user_sessions_days` deletes a session once both its last activity and
///   its expiry are older than the window.
/// - `secret_audit_log_days` bounds `secret_audit_log`, a table core does not
///   ship: it is pruned only when the member owning it contributes the purge.
/// - `agent_run_dirs_days` is how long a finished agent run keeps its run
///   directory (logs and `outputs/`) on disk; the `agent_run_dirs_cleanup` job
///   removes it and clears `agent_runs.run_dir`, the row stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_field_names,
    reason = "every field is a window in days; the unit belongs in the name"
)]
pub struct RetentionConfig {
    #[serde(default = "default_logs_days")]
    pub logs_days: u32,
    #[serde(default = "default_analytics_events_days")]
    pub analytics_events_days: u32,
    #[serde(default)]
    pub ai_request_messages_days: Option<u32>,
    #[serde(default = "default_mcp_tool_executions_days")]
    pub mcp_tool_executions_days: u32,
    #[serde(default = "default_outbox_processed_days")]
    pub outbox_processed_days: u32,
    #[serde(default = "default_ai_request_payload_raw_days")]
    pub ai_request_payload_raw_days: u32,
    #[serde(default = "default_governance_decisions_days")]
    pub governance_decisions_days: u32,
    #[serde(default = "default_engagement_events_days")]
    pub engagement_events_days: u32,
    #[serde(default = "default_fingerprint_reputation_days")]
    pub fingerprint_reputation_days: u32,
    #[serde(default = "default_archived_users_days")]
    pub archived_users_days: u32,
    #[serde(default = "default_agent_run_dirs_days")]
    pub agent_run_dirs_days: u32,
    #[serde(default = "default_user_sessions_days")]
    pub user_sessions_days: u32,
    #[serde(default = "default_secret_audit_log_days")]
    pub secret_audit_log_days: u32,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            logs_days: default_logs_days(),
            analytics_events_days: default_analytics_events_days(),
            ai_request_messages_days: None,
            mcp_tool_executions_days: default_mcp_tool_executions_days(),
            outbox_processed_days: default_outbox_processed_days(),
            ai_request_payload_raw_days: default_ai_request_payload_raw_days(),
            governance_decisions_days: default_governance_decisions_days(),
            engagement_events_days: default_engagement_events_days(),
            fingerprint_reputation_days: default_fingerprint_reputation_days(),
            archived_users_days: default_archived_users_days(),
            agent_run_dirs_days: default_agent_run_dirs_days(),
            user_sessions_days: default_user_sessions_days(),
            secret_audit_log_days: default_secret_audit_log_days(),
        }
    }
}

const fn default_agent_run_dirs_days() -> u32 {
    7
}

const fn default_user_sessions_days() -> u32 {
    90
}

const fn default_secret_audit_log_days() -> u32 {
    365
}

const fn default_logs_days() -> u32 {
    30
}

const fn default_analytics_events_days() -> u32 {
    90
}

const fn default_mcp_tool_executions_days() -> u32 {
    365
}

const fn default_outbox_processed_days() -> u32 {
    7
}

const fn default_ai_request_payload_raw_days() -> u32 {
    7
}

const fn default_governance_decisions_days() -> u32 {
    180
}

const fn default_engagement_events_days() -> u32 {
    90
}

const fn default_fingerprint_reputation_days() -> u32 {
    90
}

const fn default_archived_users_days() -> u32 {
    90
}
