//! Owner resolution for scheduled jobs.
//!
//! A job with no explicit owner runs as the profile `system_admin`. A job with
//! an explicit owner is registered whether or not that owner resolves at boot:
//! its [`JobOwner`] looks the user up again on every tick, skips the run (and
//! records the job in [`OwnerWaits`]) while no active user of that name exists,
//! and runs as that user once one does, without a restart. An owner still
//! unresolved on the live `start` pass is recorded as an `ERROR` in the `logs`
//! table. Bootstrap jobs run once at boot, so a bootstrap job whose owner is
//! absent then is skipped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::{Actor, JobName, SessionId, TraceId, UserId};
use systemprompt_logging::{LogActor, LogEntry, LogLevel};
use systemprompt_traits::DynUserProvider;
use tracing::{debug, info, warn};

use super::SchedulerService;
use super::owner_waits::OwnerWaits;
use crate::error::SchedulerResult;
use crate::models::SkippedJob;

pub(super) struct ResolvedOwners {
    map: HashMap<JobName, UserId>,
    skipped: Vec<SkippedJob>,
}

impl ResolvedOwners {
    pub(super) const fn owner_map(&self) -> &HashMap<JobName, UserId> {
        &self.map
    }

    pub(super) fn skipped_names(&self) -> impl Iterator<Item = &JobName> {
        self.skipped.iter().map(|job| &job.job_name)
    }
}

#[derive(Clone)]
pub(super) enum JobOwner {
    Resolved(UserId),
    Named(NamedOwner),
}

#[derive(Clone)]
pub(super) struct NamedOwner {
    pub(super) name: String,
    pub(super) users: Option<DynUserProvider>,
    pub(super) waits: OwnerWaits,
}

impl JobOwner {
    pub(super) async fn actor(&self, job_name: &JobName) -> Option<Actor> {
        let user_id = match self {
            Self::Resolved(user_id) => user_id.clone(),
            Self::Named(named) => named.resolve(job_name).await?,
        };
        Some(Actor::job(user_id, job_name.as_str()))
    }
}

impl NamedOwner {
    async fn resolve(&self, job_name: &JobName) -> Option<UserId> {
        let found = match &self.users {
            Some(users) => users.find_by_name(&self.name).await,
            None => Ok(None),
        };
        match found {
            Ok(Some(user)) if user.is_active => {
                if self.waits.resolved(job_name) {
                    info!(job_name = %job_name, owner = %user.id, "job owner now resolves; the job runs");
                }
                Some(user.id)
            },
            Ok(_) => {
                if self.waits.wait(job_name, &self.name) {
                    warn!(job_name = %job_name, owner = %self.name, "job owner is not an active user; waiting for it");
                } else {
                    debug!(job_name = %job_name, owner = %self.name, "job still waiting for its owner; tick skipped");
                }
                None
            },
            Err(error) => {
                self.waits.wait(job_name, &self.name);
                warn!(job_name = %job_name, owner = %self.name, %error, "job owner lookup failed; tick skipped");
                None
            },
        }
    }
}

impl SchedulerService {
    pub(super) async fn resolve_owners(&self, emit_logs: bool) -> SchedulerResult<ResolvedOwners> {
        let system_admin_id = &self.system_admin_id;
        let mut map = HashMap::with_capacity(self.config.jobs.len());
        let mut skipped = Vec::new();
        for job in self.config.jobs.iter().filter(|j| j.enabled) {
            let Some(owner) = &job.owner else {
                map.insert(job.name.clone(), system_admin_id.clone());
                continue;
            };
            let active = match &self.users {
                Some(users) => users
                    .find_by_name(owner.as_str())
                    .await?
                    .filter(|u| u.is_active),
                None => None,
            };
            if let Some(user) = active {
                debug!(job_name = %job.name, owner = %user.id, "resolved job owner");
                map.insert(job.name.clone(), user.id);
            } else {
                warn!(job_name = %job.name, owner = %owner, "job owner is not an active user yet; the job waits for it");
                skipped.push(SkippedJob {
                    job_name: job.name.clone(),
                    owner: owner.as_str().to_owned(),
                    reason: "configured owner is not an active user yet".to_owned(),
                });
            }
        }
        if emit_logs && !skipped.is_empty() {
            self.persist_waiting_owner_errors(&skipped).await;
        }
        Ok(ResolvedOwners { map, skipped })
    }

    pub(super) fn job_owner(&self, owner: Option<&str>, waits: &OwnerWaits) -> JobOwner {
        owner.map_or_else(
            || JobOwner::Resolved(self.system_admin_id.clone()),
            |name| {
                JobOwner::Named(NamedOwner {
                    name: name.to_owned(),
                    users: self.users.clone(),
                    waits: waits.clone(),
                })
            },
        )
    }

    async fn persist_waiting_owner_errors(&self, skipped: &[SkippedJob]) {
        let repository = &self.logging_repository;
        let system_admin_id = self.system_admin_id.clone();
        for job in skipped {
            let actor = LogActor::new(
                system_admin_id.clone(),
                SessionId::system(),
                TraceId::generate(),
            );
            let entry = LogEntry::new(
                LogLevel::Error,
                "scheduler",
                format!(
                    "Job '{}' declares owner '{}' which is not an active user; the job is \
                     registered and waits, running on the first tick after that user exists. \
                     Remove the owner to default to the system admin.",
                    job.job_name, job.owner
                ),
                actor,
            );
            let entry = match self.log_instance_id.as_ref() {
                Some(instance_id) => entry.with_instance_id(instance_id.clone()),
                None => entry,
            };
            if let Err(error) = repository.log(entry).await {
                warn!(error = %error, job_name = %job.job_name, "failed to persist scheduler owner error to logs");
            }
        }
    }
}
