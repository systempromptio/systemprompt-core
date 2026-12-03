//! The errors of the routines crate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use thiserror::Error;

use crate::clock::CronProblem;

/// What went wrong reading a routine, its schedule or its store.
#[derive(Debug, Error)]
pub enum RoutinesError {
    #[error("{kind} must not be empty")]
    EmptyId { kind: &'static str },
    #[error("the schedule cannot run: {0}")]
    Cron(CronProblem),
    #[error("unknown time zone {zone}")]
    UnknownZone { zone: String },
    #[error("the stored routines could not be read: {0}")]
    Decode(#[from] serde_json::Error),
    #[error("no routine {routine} in the store")]
    UnknownRoutine { routine: String },
    #[error("no run {run} in the store")]
    UnknownRun { run: String },
    #[error("the stored routines could not be written: {0}")]
    Io(#[from] std::io::Error),
}
