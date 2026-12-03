//! Job draining the `user_session_activity` projection.
//!
//! The queue holds users whose latest session activity may have left with a
//! deleted or moved session, and the users an upgrade queued before the table
//! existed. Inserts and activity
//! bumps are stamped by the statement triggers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use async_trait::async_trait;
use systemprompt_traits::{Job, JobContext, JobResult, ProviderResult};

use systemprompt_database::projection::drain_projection;
use systemprompt_extension::ProjectionDrain;

const DRAIN: ProjectionDrain = ProjectionDrain {
    projection: "user_session_activity",
    projector: "refresh_user_session_activity",
    batch: 500,
    budget: Duration::from_secs(20),
};

#[derive(Debug, Clone, Copy)]
pub struct UserSessionActivityRollupJob;

#[async_trait]
impl Job for UserSessionActivityRollupJob {
    fn name(&self) -> &'static str {
        "user_session_activity_rollup"
    }

    fn description(&self) -> &'static str {
        "Drains queued users into their stored latest session activity"
    }

    fn schedule(&self) -> &'static str {
        "20 * * * * *"
    }

    fn default_schedule(&self) -> Option<&'static str> {
        Some("20 * * * * *")
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        drain_projection(ctx, &DRAIN).await
    }
}
