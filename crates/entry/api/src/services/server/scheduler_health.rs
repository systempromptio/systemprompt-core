//! Record of jobs the scheduler dropped at startup, owned by the server.
//!
//! [`SchedulerHealth::record`] is called after
//! [`systemprompt_scheduler::SchedulerService::start`] returns, with the jobs
//! that could not be registered, and [`SchedulerHealth::track_owner_waits`]
//! with the live set of jobs waiting for their configured owner.
//! [`handle_health`] reads both to report the scheduler as `degraded` so a
//! partially idle scheduler surfaces in monitoring instead of failing
//! silently; a waiting job leaves the report on the tick its owner resolves.
//!
//! [`handle_health`]: super::health::handle_health
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{PoisonError, RwLock};

use systemprompt_scheduler::{OwnerWaits, SkippedJob, WaitingJob};

/// The scheduler's startup degradation for one API server.
///
/// Built once in `bind_and_serve` and handed to the health route as an axum
/// extension; a second server in the same process (tests) has its own.
#[derive(Debug, Default)]
pub struct SchedulerHealth {
    degraded: RwLock<Vec<SkippedJob>>,
    owner_waits: RwLock<OwnerWaits>,
}

impl SchedulerHealth {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, jobs: Vec<SkippedJob>) {
        *self
            .degraded
            .write()
            .unwrap_or_else(PoisonError::into_inner) = jobs;
    }

    pub fn track_owner_waits(&self, waits: OwnerWaits) {
        *self
            .owner_waits
            .write()
            .unwrap_or_else(PoisonError::into_inner) = waits;
    }

    #[must_use]
    pub fn waiting_for_owner(&self) -> Vec<WaitingJob> {
        self.owner_waits
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .waiting()
    }

    #[must_use]
    pub fn degraded(&self) -> Vec<SkippedJob> {
        self.degraded
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
