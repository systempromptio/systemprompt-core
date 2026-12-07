//! Scheduled sessions: a stored prompt, agent, workspace and cron cadence
//! that starts a `Remote` session as its owner each time it fires.
//!
//! [`ScheduleService`] keeps an owner's schedules in `session_schedules`
//! ([`ScheduleRepository`]) and serves them as the wire's
//! [`ScheduleSummary`]: create, list, read, edit, pause or resume, delete
//! and fire now. Reading one returns it with its prompt. A schedule another
//! user owns is not found. A cadence is a cron expression read in its IANA
//! time zone, UTC when it names none ([`Cadence`]).
//! [`SessionScheduleJob`] fires what is due once a minute; a schedule whose
//! fires keep starting nothing is paused with `RepeatedFailure` until its owner
//! resumes it, and the owner is told of each failed fire and of the pause.
//! A schedule names an agent its owner may run, checked at create, edit and
//! every fire; a fire whose owner may no longer run the agent pauses the
//! schedule with `AgentNotPermitted` and tells the owner.
//!
//! A schedule is the instance's: it does not depend on a device being on,
//! so it only ever starts `Remote` sessions.
//!
//! [`ScheduleSummary`]: systemprompt_models::sessions::ScheduleSummary
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod agents;
mod cadence;
mod convert;
mod error;
mod fire;
mod job;
mod notify;
mod repository;
mod rows;
mod service;

pub use agents::ScheduleAgents;
pub use cadence::Cadence;
pub use error::{MAX_SCHEDULE_NAME_LEN, ScheduleError, ScheduleResult};
pub use fire::{FirePass, MAX_CONSECUTIVE_FAILURES};
pub use job::SessionScheduleJob;
pub use notify::{
    FailedFire, FailureNotice, SCHEDULE_FAILED_KIND, SCHEDULE_FINISHED_KIND, SCHEDULE_PAUSED_KIND,
    ScheduleNotices, ScheduleVisibility, ScheduledSessionNotices, failure_event, finished_event,
};
pub use repository::ScheduleRepository;
pub use rows::{FireRecord, ScheduleDefinition, ScheduleRow};
pub use service::ScheduleService;
