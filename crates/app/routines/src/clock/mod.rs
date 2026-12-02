//! The local clock: when a routine runs next, and what to do with occurrences
//! that came due.
//!
//! Pure: every function takes the time it reads as an argument. Exactly once
//! rests on the occurrence key (`StoredRoutine::due`), written before a run
//! starts; an occurrence at or before it never starts again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod cron;
mod next;
mod once;
mod plan;
mod retry;
mod tick;

pub use cron::{CronProblem, ZonedCron, cron_problem};
pub use next::{finished, floor, next_run, occurrences, oldest};
pub use once::parse_once;
pub use plan::{ClockPlan, MissReason, PlanInput, PlanRecord, PlannedRun, RecordState, plan};
pub use retry::{retry_due, retry_plan};
pub use tick::{DueRun, start_now, tick};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const GRACE: i64 = 5 * MINUTE;
pub const SOON: i64 = 15 * MINUTE;
pub const NAP: i64 = MINUTE;
pub const WAIT: i64 = 30_000;
pub const LIMIT: usize = 100;
pub const HOURS: f64 = 6.0;
