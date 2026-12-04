//! Scheduled sessions: a stored prompt, agent, workspace and cron cadence
//! that starts a `Remote` session as its owner each time it fires.
//!
//! [`ScheduleService`] keeps an owner's schedules in `session_schedules`
//! ([`ScheduleRepository`]) and serves them as the wire's
//! [`ScheduleSummary`]: create, list, read, edit, pause or resume, delete
//! and fire now. Reading one returns it with its prompt. A schedule another
//! user owns is not found. A cadence is a cron expression in UTC ([`Cadence`]).
//! [`SessionScheduleJob`] fires what is due once a minute; a schedule whose
//! fires keep starting nothing is paused with `RepeatedFailure` until its owner
//! resumes it.
//!
//! A schedule is the instance's: it does not depend on a device being on,
//! so it only ever starts `Remote` sessions.
//!
//! [`ScheduleSummary`]: systemprompt_models::sessions::ScheduleSummary
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod cadence;
mod convert;
mod error;
mod job;
mod repository;
mod rows;
mod service;

pub use cadence::Cadence;
pub use error::{MAX_SCHEDULE_NAME_LEN, ScheduleError, ScheduleResult};
pub use job::SessionScheduleJob;
pub use repository::ScheduleRepository;
pub use rows::{FireRecord, ScheduleDefinition, ScheduleRow};
pub use service::{FirePass, MAX_CONSECUTIVE_FAILURES, ScheduleService};
