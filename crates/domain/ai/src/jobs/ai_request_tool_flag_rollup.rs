//! Job draining the `ai_request_tool_flag` projection: requests an
//! upgrade queued before their offered-tools flag was stamped. New rows are
//! stamped by the gateway admission and the offered-tools upsert.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use async_trait::async_trait;
use systemprompt_traits::{Job, JobContext, JobResult, ProviderResult};

use systemprompt_database::projection::drain_projection;
use systemprompt_extension::ProjectionDrain;

const DRAIN: ProjectionDrain = ProjectionDrain {
    projection: "ai_request_tool_flag",
    projector: "refresh_ai_request_tool_flag",
    batch: 500,
    budget: Duration::from_secs(20),
};

#[derive(Debug, Clone, Copy)]
pub struct AiRequestToolFlagRollupJob;

#[async_trait]
impl Job for AiRequestToolFlagRollupJob {
    fn name(&self) -> &'static str {
        "ai_request_tool_flag_rollup"
    }

    fn description(&self) -> &'static str {
        "Drains queued AI requests into their stored offered-tools flag"
    }

    fn schedule(&self) -> &'static str {
        "55 * * * * *"
    }

    fn default_schedule(&self) -> Option<&'static str> {
        Some("55 * * * * *")
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        drain_projection(ctx, &DRAIN).await
    }
}
