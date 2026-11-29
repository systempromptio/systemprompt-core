//! The session header: the open session's title, run state and change
//! summary.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::run::RunStatus;
use systemprompt_engine::store::{DiffSummary, Session};

/// The run as the header shows it; `Retry` waits `next_ms` for the next
/// attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunPhase {
    Idle,
    Busy,
    Retry { attempt: u32, next_ms: u64 },
}

impl From<&RunStatus> for RunPhase {
    fn from(status: &RunStatus) -> Self {
        match status {
            RunStatus::Idle => Self::Idle,
            RunStatus::Busy => Self::Busy,
            RunStatus::Retry {
                attempt, next_ms, ..
            } => Self::Retry {
                attempt: *attempt,
                next_ms: *next_ms,
            },
        }
    }
}

/// Whether there is a session to describe: `Loading` while it is still read,
/// `Missing` once read and absent (deleted or never there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderState {
    Loading,
    Missing,
    Ready(SessionHeader),
}

/// The open session's header.
///
/// `title` is `None` when empty (the surface names
/// it untitled); `reverted` while a revert hides later messages; `child` for a
/// subagent run; `failed` when the last run ended in a failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHeader {
    pub title: Option<String>,
    pub run: RunPhase,
    pub changes: DiffSummary,
    pub reverted: bool,
    pub child: bool,
    pub failed: bool,
}

impl HeaderState {
    #[must_use]
    pub fn new(loaded: bool, session: Option<&Session>, status: &RunStatus, failed: bool) -> Self {
        match (loaded, session) {
            (_, Some(session)) => Self::Ready(SessionHeader {
                title: Some(session.title.trim())
                    .filter(|title| !title.is_empty())
                    .map(str::to_owned),
                run: RunPhase::from(status),
                changes: session.summary,
                reverted: session.revert.is_some(),
                child: session.is_child(),
                failed,
            }),
            (false, None) => Self::Loading,
            (true, None) => Self::Missing,
        }
    }
}
