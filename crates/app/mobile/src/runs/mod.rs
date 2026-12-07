//! The runs slice: the caller's runs page by page with starting a `Remote`
//! one ([`RunList`]), one run's live events, outputs and cancellation
//! ([`RunDetail`]), the schedules that start runs ([`RunSchedules`]), and
//! the state of one run's MCP connections ([`Runs::session_connections`]).
//!
//! Each surface holds its machine; releasing it stops its callbacks, and
//! releasing a [`RunDetail`] closes the run's stream. The stream closes
//! with the app in the background and resumes from its last event in the
//! foreground.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod connections;
mod detail;
mod list;
mod model;
mod schedules;
mod week;

use std::sync::Arc;

use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::ContextId;

pub use detail::{RunDetail, RunDetailListener, RunDetailSnapshot};
pub use list::{RunList, RunListListener, RunListSnapshot, RunStart};
pub use schedules::{RunSchedules, RunSchedulesListener, RunSchedulesSnapshot, ScheduleOutcome};
use systemprompt_harness::client::core::features::RUNS;
pub use week::{ScheduleWeekRuns, WeekRun, WeekRunsSnapshot, week_runs_of};

use crate::app::App;
use crate::error::MobileError;
use crate::features;

/// The runs slice of the signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Runs {
    context: ClientContext,
}

#[uniffi::export]
impl App {
    pub fn runs(&self) -> Result<Arc<Runs>, MobileError> {
        let (_signed_in, context) = features::admitted(self, RUNS)?;
        Ok(Arc::new(Runs { context }))
    }
}

#[uniffi::export]
impl Runs {
    pub fn list(&self) -> Result<Arc<RunList>, MobileError> {
        RunList::build(features::live(&self.context)?)
    }

    pub fn schedules(&self) -> Result<Arc<RunSchedules>, MobileError> {
        RunSchedules::build(features::live(&self.context)?)
    }

    pub async fn open(&self, context_id: ContextId) -> Result<Arc<RunDetail>, MobileError> {
        RunDetail::open(features::live(&self.context)?.clone(), context_id).await
    }
}
