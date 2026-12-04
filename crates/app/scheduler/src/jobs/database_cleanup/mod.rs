//! The one retention job: bounded, batched deletes (and body releases) over
//! every high-volume operational table, with the windows read from
//! `profile.retention`. Each [`RetentionTarget`] dispatches to the
//! `RetentionPurge` its owning member contributes (`RetentionDecl::Purge`);
//! a target whose owner is not admitted is not pruned, and two purges for one
//! table refuse the run.
//!
//! Deletion requires `enforce`; without it the job only reports each window
//! and deletes nothing.
//!
//! Tables are deleted message rows first, so the request rows they hang off
//! are still present for the cascade-free path. Quota windows are at most a
//! month plus the carry-forward, so a bucket older than `QUOTA_BUCKET_DAYS`
//! can never be read again.
//!
//! A member's retention hold (`RetentionDecl::Hold`) clamps a
//! target's cutoff to the earliest watermark it reports, and a hold that
//! cannot answer withholds the target for the run; the pass line and the job
//! message name the hold either way.
//!
//! Before the passes the run deletes log rows whose user is gone and runs
//! every admitted `RetentionSweep` (the AI crate's fails orphaned pending
//! requests); after them the users member's `DynUserRetention` purges
//! archived users past `retention.archived_users_days` that are not under
//! legal hold. With no such provider neither user pass runs. A run in
//! which any archived user's purge was incomplete reports the count
//! (`incomplete_purges`) and is not a success.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod holds;
pub(crate) mod kernel_purges;
mod orphans;
mod tables;

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use systemprompt_database::DbPool;
use systemprompt_extension::AdmittedSchedule;
pub use systemprompt_extension::RetentionTarget;
use systemprompt_manifest::profile::RetentionConfig;
use systemprompt_traits::{
    ArchivedUserPurge, DynUserRetention, Job, JobContext, JobResult, ProviderResult,
};
use tracing::debug;

use crate::services::scheduling::kernel_handles;

use self::holds::HoldOutcome;
use self::orphans::{delete_orphaned_logs, run_sweeps};
use self::tables::{PassRunner, RetentionOwners, RetentionPass};

const QUOTA_BUCKET_DAYS: u32 = 62;

#[derive(Debug, Clone, Copy)]
pub struct DatabaseCleanupJob;

#[async_trait]
impl Job for DatabaseCleanupJob {
    fn name(&self) -> &'static str {
        "database_cleanup"
    }

    fn description(&self) -> &'static str {
        "Deletes logs, analytics events, stored AI request messages, MCP tool executions, processed outbox rows, engagement events, idle fingerprint reputations, idle expired user sessions and secret audit rows past their profile.retention windows, in batches; deletion requires enforce"
    }

    fn schedule(&self) -> &'static str {
        "0 0 3 * * *"
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        let start_time = Instant::now();
        let db_pool = Arc::clone(ctx.get::<DbPool>()?);
        let app = kernel_handles(ctx)?.app();
        let mut retention = app
            .kernel()
            .state()
            .get::<Arc<systemprompt_manifest::Config>>()?
            .retention;
        // Why: the parameter predates the profile block and operators still
        // pass it from the CLI; it stays as an override for the logs window.
        if let Some(days) = ctx.get_parameter_parsed::<u32>("log_retention_days")? {
            retention.logs_days = days;
        }
        let schedule = ctx.get::<AdmittedSchedule>()?;
        let owners = RetentionOwners::discover(schedule)?;

        debug!("Job started");
        let users = app.kernel().state().find::<DynUserRetention>().cloned();
        let orphaned = delete_orphaned_logs(&db_pool, users.as_ref(), ctx.enforce()).await?;
        run_sweeps(ctx, schedule).await?;
        let plan: Vec<_> = plan(
            &retention,
            app.kernel()
                .state()
                .get::<systemprompt_loader::ServicesState>()?,
        )
        .into_iter()
        .filter(|(target, _)| {
            let owned = owners.owns(*target);
            if !owned {
                debug!(
                    table = target.table(),
                    "no admitted member purges this target"
                );
            }
            owned
        })
        .collect();
        let holds = schedule.holds();
        let mut passes = Vec::with_capacity(plan.len());
        let mut total = orphaned;
        let runner = PassRunner {
            ctx,
            owners: &owners,
            holds: &holds,
            enforce: ctx.enforce(),
            started: start_time,
        };
        for (target, days) in plan {
            let pass = runner.run(target, days).await?;
            total += pass.deleted;
            passes.push(pass);
        }

        let archived = if let Some(users) = users {
            users
                .purge_archived(ctx, retention.archived_users_days, ctx.enforce())
                .await?
        } else {
            debug!("no user retention is provided; archived users are not purged");
            ArchivedUserPurge::default()
        };
        total += archived.purged;

        let duration_ms = u64::try_from(start_time.elapsed().as_millis()).unwrap_or(u64::MAX);
        debug!(total_deleted = total, duration_ms, "Job completed");
        let message = format!(
            "{} archived_users={} incomplete_purges={}",
            summary(orphaned, &passes),
            archived.purged,
            archived.incomplete
        );
        let result = if archived.incomplete == 0 {
            JobResult::success().with_message(message)
        } else {
            JobResult::failure(message)
        };
        Ok(result
            .with_stats(total, withheld(&passes).saturating_add(archived.incomplete))
            .with_duration(duration_ms))
    }
}

fn plan(
    retention: &RetentionConfig,
    services: &systemprompt_loader::ServicesState,
) -> Vec<(RetentionTarget, u32)> {
    let messages_days = retention
        .ai_request_messages_days
        .unwrap_or_else(|| services.config().ai.history.retention_days);
    vec![
        (RetentionTarget::Logs, retention.logs_days),
        (
            RetentionTarget::AnalyticsEvents,
            retention.analytics_events_days,
        ),
        (RetentionTarget::AiRequestMessages, messages_days),
        (
            RetentionTarget::McpToolExecutions,
            retention.mcp_tool_executions_days,
        ),
        (
            RetentionTarget::EventOutbox,
            retention.outbox_processed_days,
        ),
        (
            RetentionTarget::AiRequestPayloads,
            retention.ai_request_payload_raw_days,
        ),
        (
            RetentionTarget::GovernanceDecisions,
            retention.governance_decisions_days,
        ),
        (RetentionTarget::AiQuotaBuckets, QUOTA_BUCKET_DAYS),
        (
            RetentionTarget::EngagementEvents,
            retention.engagement_events_days,
        ),
        (
            RetentionTarget::FingerprintReputation,
            retention.fingerprint_reputation_days,
        ),
        (RetentionTarget::UserSessions, retention.user_sessions_days),
        (
            RetentionTarget::SecretAuditLog,
            retention.secret_audit_log_days,
        ),
    ]
}

fn withheld(passes: &[RetentionPass]) -> u64 {
    let count = passes
        .iter()
        .filter(|pass| matches!(pass.hold, HoldOutcome::Withheld(_)))
        .count();
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn summary(orphaned: u64, passes: &[RetentionPass]) -> String {
    let mut parts = vec![format!("orphaned_logs={orphaned}")];
    parts.extend(passes.iter().map(|pass| {
        let held = match pass.hold {
            HoldOutcome::None => String::new(),
            HoldOutcome::Clamped(hold) => format!("@held:{hold}"),
            HoldOutcome::Withheld(hold) => return format!("{}=withheld:{hold}", pass.table),
        };
        format!(
            "{}={}{}{held}",
            pass.table,
            pass.deleted,
            if pass.complete { "" } else { "+" }
        )
    }));
    parts.join(" ")
}
