//! Domain models exposed by the scheduler crate.
//!
//! This module re-exports [`JobConfig`] / [`SchedulerConfig`] from
//! `systemprompt-models` and defines the persistence-layer types
//! ([`ScheduledJob`], [`JobStatus`]) used by [`crate::repository`].
//!
//! The crate-wide error type lives in [`crate::error`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{InstanceId, JobName, ScheduledJobId};

pub use systemprompt_manifest::services::{JobConfig, SchedulerConfig};

/// A job dropped from the schedule: registration failed, or (for a bootstrap
/// pass) its explicit owner did not resolve.
///
/// Surfaced in the scheduler health signal and persisted to the `logs` table
/// so a misconfigured owner is observable rather than silently dropped.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkippedJob {
    pub job_name: JobName,
    pub owner: String,
    pub reason: String,
}

/// A registered job whose configured owner is not an active user yet.
///
/// Its ticks are skipped until a user of that name exists; the scheduler
/// health signal lists it as waiting for its owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingJob {
    pub job_name: JobName,
    pub owner: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Success,
    Failed,
}

impl JobStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failed => "failed",
        }
    }
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// One recorded run of a scheduled job, as written to its `scheduled_jobs`
/// row. Recording a run also advances `run_count`.
///
/// `message` is what a successful run reports about itself
/// (`JobResult::message`), kept across later runs that say nothing.
#[derive(Debug, Clone, Copy)]
pub struct JobRunRecord<'a> {
    pub status: JobStatus,
    pub error: Option<&'a str>,
    pub message: Option<&'a str>,
    pub next_run: Option<DateTime<Utc>>,
    pub instance_id: &'a InstanceId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledJob {
    pub id: ScheduledJobId,
    pub job_name: JobName,
    pub schedule: String,
    pub enabled: bool,
    pub last_run: Option<DateTime<Utc>>,
    pub next_run: Option<DateTime<Utc>>,
    pub last_status: Option<String>,
    pub last_error: Option<String>,
    pub last_message: Option<String>,
    pub last_instance_id: Option<InstanceId>,
    pub run_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
