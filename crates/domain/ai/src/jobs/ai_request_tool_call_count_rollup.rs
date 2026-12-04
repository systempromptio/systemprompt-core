//! Job draining the `ai_request_tool_call_count` projection: requests an
//! upgrade queued because they held tool calls before `tool_call_count`
//! existed. New tool calls are counted by the statement triggers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use async_trait::async_trait;
use systemprompt_traits::{Job, JobContext, JobResult, ProviderResult};

use systemprompt_database::projection::drain_projection;
use systemprompt_extension::ProjectionDrain;

const DRAIN: ProjectionDrain = ProjectionDrain {
    projection: "ai_request_tool_call_count",
    projector: "refresh_ai_request_tool_call_count",
    batch: 500,
    budget: Duration::from_secs(20),
};

#[derive(Debug, Clone, Copy)]
pub struct AiRequestToolCallCountRollupJob;

#[async_trait]
impl Job for AiRequestToolCallCountRollupJob {
    fn name(&self) -> &'static str {
        "ai_request_tool_call_count_rollup"
    }

    fn description(&self) -> &'static str {
        "Drains queued AI requests into their stored tool-call count"
    }

    fn schedule(&self) -> &'static str {
        "5 * * * * *"
    }

    fn default_schedule(&self) -> Option<&'static str> {
        Some("5 * * * * *")
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        drain_projection(ctx, &DRAIN).await
    }
}
