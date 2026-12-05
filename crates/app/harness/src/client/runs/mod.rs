//! Runs: the caller's sessions, one run, and the schedules that start runs.
//!
//! The caller's sessions in every mode, filtered and paged
//! ([`RunList`], which also starts a `Remote` run), one run's live events,
//! outputs and cancellation ([`Run`]), and the schedules that start runs
//! ([`Schedules`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod detail;
mod list;
mod schedules;
mod transcript;

pub use detail::{Run, RunAction, RunState};
pub use list::{RunFilter, RunList, RunListAction, RunListState, Started};
pub use schedules::{ScheduleChange, Schedules, SchedulesAction, SchedulesState};
pub use systemprompt_screens::schedules::{ScheduleLine, ScheduleNote, SchedulesView};
