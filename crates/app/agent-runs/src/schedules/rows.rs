//! The `session_schedules` row shapes: a schedule as stored, what its owner
//! sets on it, and what one fire leaves behind.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AgentName, ScheduledJobId, UserId};

/// A schedule as stored.
#[derive(Debug, Clone)]
pub struct ScheduleRow {
    pub id: ScheduledJobId,
    pub user_id: UserId,
    pub name: String,
    pub agent_name: AgentName,
    pub prompt: String,
    // JSON: the schedule's `WorkspaceSource`, stored as written.
    pub workspace: serde_json::Value,
    pub cron: Option<String>,
    pub time_zone: Option<String>,
    pub model: Option<String>,
    pub pause_reason: Option<String>,
    pub failures: i32,
    pub next_fire_at: Option<DateTime<Utc>>,
    pub last_fired_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// What an owner sets on a schedule: on create, and again on each edit.
#[derive(Debug, Clone, Copy)]
pub struct ScheduleDefinition<'a> {
    pub name: &'a str,
    pub agent: &'a AgentName,
    pub prompt: &'a str,
    // JSON: the schedule's `WorkspaceSource`, stored as written.
    pub workspace: &'a serde_json::Value,
    pub cron: Option<&'a str>,
    pub time_zone: Option<&'a str>,
    pub model: Option<&'a str>,
    pub next_fire_at: Option<DateTime<Utc>>,
}

/// What one fire left behind.
#[derive(Debug, Clone, Copy)]
pub struct FireRecord<'a> {
    pub fired_at: DateTime<Utc>,
    pub failures: i32,
    pub pause_reason: Option<&'a str>,
}
