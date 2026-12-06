//! The scheduler member: schemas, migrations, the kernel's built-in jobs and
//! the admin CLI and services-bundle routes.
//!
//! It owns the `scheduled_jobs` and `scheduled_job_runs`, config-plane and
//! licence check-in schemas and migrations, and the built-in jobs (config
//! reconcile, licence check-in, the drainers of kernel-owned projections,
//! database cleanup and Vertex discovery). It contributes the admin CLI set at
//! `/api/v1/admin/cli` and the services status and refresh set at
//! `/api/v1/admin/services` (see [`crate::http`]); their shapes and paths are
//! the reference composition's rows for `scheduler`, a required member, so a
//! profile cannot disable it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

use crate::http::{cli_routes, services_routes};
use crate::jobs::{
    BackfillRollupsJob, ConfigReconcileJob, DatabaseCleanupJob, LicenceCheckinJob,
    LogSummaryRollupJob, OutboxBacklogRollupJob, SessionBotTypeRollupJob, TraceFactsRollupJob,
    VertexDiscoveryJob,
};

pub(crate) const SCHEDULER_MEMBER_ID: &str = "scheduler";

#[derive(Debug, Clone, Copy, Default)]
pub struct SchedulerExtension;

impl Extension for SchedulerExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: SCHEDULER_MEMBER_ID,
            name: "Scheduler",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        for schema in schemas() {
            c.schema(schema);
        }
        c.migrations(extension_migrations!())
            .job(ConfigReconcileJob)
            .job(LicenceCheckinJob)
            .job(BackfillRollupsJob)
            .job(LogSummaryRollupJob)
            .job(OutboxBacklogRollupJob)
            .job(SessionBotTypeRollupJob)
            .job(TraceFactsRollupJob)
            .job(DatabaseCleanupJob)
            .job(VertexDiscoveryJob)
            .routes(cli_routes())
            .routes(services_routes());
        crate::jobs::database_cleanup::kernel_purges::contribute(c);
        Ok(())
    }
}

fn schemas() -> Vec<SchemaDefinition> {
    vec![
        SchemaDefinition::new(
            "scheduled_jobs",
            include_str!("../schema/scheduled_jobs.sql"),
        )
        .with_required_columns(vec!["id".into(), "job_name".into(), "created_at".into()]),
        SchemaDefinition::new(
            "scheduled_job_runs",
            include_str!("../schema/scheduled_job_runs.sql"),
        )
        .with_required_columns(vec![
            "job_name".into(),
            "scheduled_at".into(),
            "instance_key".into(),
            "fencing_token".into(),
        ]),
        SchemaDefinition::new(
            "config_plane_state",
            include_str!("../schema/config_plane_state.sql"),
        )
        .with_required_columns(vec!["plane".into(), "authority".into(), "outcome".into()]),
        SchemaDefinition::new(
            "config_change_audit",
            include_str!("../schema/config_change_audit.sql"),
        )
        .with_required_columns(vec![
            "id".into(),
            "plane".into(),
            "entity".into(),
            "before_value".into(),
            "after_value".into(),
        ]),
        SchemaDefinition::new(
            "config_plane_base",
            include_str!("../schema/config_plane_base.sql"),
        )
        .with_required_columns(vec![
            "plane".into(),
            "entity".into(),
            "declared_hash".into(),
            "source".into(),
        ]),
        SchemaDefinition::new(
            "config_conflicts",
            include_str!("../schema/config_conflicts.sql"),
        )
        .with_required_columns(vec![
            "id".into(),
            "plane".into(),
            "entity".into(),
            "file_hash".into(),
            "db_hash".into(),
        ]),
        SchemaDefinition::new(
            "licence_checkin_state",
            include_str!("../schema/licence_checkin_state.sql"),
        )
        .with_required_columns(vec![
            "id".into(),
            "last_attempt_at".into(),
            "last_success_at".into(),
            "last_error".into(),
        ]),
    ]
}
