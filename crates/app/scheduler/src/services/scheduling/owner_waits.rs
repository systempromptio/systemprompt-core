//! The live set of registered jobs waiting for their configured owner.
//!
//! A job whose configured owner is not an active user is still put on the cron
//! loop; each tick resolves the owner again, skips the run while it is absent
//! and runs as soon as it resolves. [`OwnerWaits`] is the shared record of
//! which jobs are waiting, read by the server's health route.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use systemprompt_identifiers::JobName;

use crate::models::WaitingJob;

/// Registered jobs whose configured owner has not resolved, keyed by job.
///
/// Cheap to clone: every clone shares one set, so the handle a caller takes
/// from [`super::SchedulerStartup`] keeps reflecting the tickers' view.
#[derive(Debug, Clone, Default)]
pub struct OwnerWaits {
    jobs: Arc<RwLock<HashMap<JobName, String>>>,
}

impl OwnerWaits {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn waiting(&self) -> Vec<WaitingJob> {
        let mut jobs: Vec<WaitingJob> = self
            .jobs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(job_name, owner)| WaitingJob {
                job_name: job_name.clone(),
                owner: owner.clone(),
            })
            .collect();
        jobs.sort_by(|a, b| a.job_name.as_str().cmp(b.job_name.as_str()));
        jobs
    }

    #[must_use]
    pub fn is_waiting(&self, job_name: &JobName) -> bool {
        self.jobs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(job_name)
    }

    pub(super) fn wait(&self, job_name: &JobName, owner: &str) -> bool {
        self.jobs
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(job_name.clone(), owner.to_owned())
            .is_none()
    }

    pub(super) fn resolved(&self, job_name: &JobName) -> bool {
        self.jobs
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(job_name)
            .is_some()
    }
}
