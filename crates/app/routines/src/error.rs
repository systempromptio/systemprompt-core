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
    #[error("unknown time zone {0}")]
    UnknownZone(String),
    #[error("the stored routines could not be read: {0}")]
    Decode(#[from] serde_json::Error),
    #[error("no routine {0} in the store")]
    UnknownRoutine(String),
    #[error("no run {0} in the store")]
    UnknownRun(String),
    #[error("the stored routines could not be written: {0}")]
    Io(#[from] std::io::Error),
}
