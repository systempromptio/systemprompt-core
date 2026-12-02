//! `scheduled_jobs` table access — read replica + write pool wrapper.
//!
//! A node's registration only inserts a row or refreshes its schedule: the
//! `enabled` flag an operator sets survives every boot, and no boot path
//! deletes a row. Rows are removed only by
//! [`JobRepository::delete_unregistered_jobs`], which `infra jobs prune`
//! calls after the operator confirms.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::SchedulerResult;
use crate::models::{JobRunRecord, ScheduledJob};
use chrono::Utc;
use sqlx::PgPool;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{InstanceId, JobName, ScheduledJobId};

macro_rules! scheduled_job {
    ($row:expr) => {{
        let row = $row;
        ScheduledJob {
            id: ScheduledJobId::new(row.id),
            job_name: JobName::new(row.job_name),
            schedule: row.schedule,
            enabled: row.enabled,
            last_run: row.last_run,
            next_run: row.next_run,
            last_status: row.last_status,
            last_error: row.last_error,
            last_message: row.last_message,
            last_instance_id: row.last_instance_id.map(InstanceId::new),
            run_count: row.run_count,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }};
}

#[derive(Debug, Clone)]
pub struct JobRepository {
    pool: Arc<PgPool>,
    write_pool: Arc<PgPool>,
}

impl JobRepository {
    pub fn new(db: &DbPool) -> Self {
        let pool = db.pool();
        let write_pool = db.write_pool();
        Self { pool, write_pool }
    }

    pub async fn upsert_job(
        &self,
        job_name: &JobName,
        schedule: &str,
        enabled: bool,
    ) -> SchedulerResult<()> {
        let id = ScheduledJobId::generate();
        let now = Utc::now();

        sqlx::query!(
            r#"
            INSERT INTO scheduled_jobs (id, job_name, schedule, enabled, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT(job_name) DO UPDATE SET
                schedule = EXCLUDED.schedule,
                updated_at = EXCLUDED.updated_at
            "#,
            id as _,
            job_name as _,
            schedule,
            enabled,
            now,
            now
        )
        .execute(&*self.write_pool)
        .await?;

        Ok(())
    }

    pub async fn delete_unregistered_jobs(
        &self,
        names: &[JobName],
        registered: &[JobName],
    ) -> SchedulerResult<u64> {
        if names.is_empty() || registered.is_empty() {
            return Ok(0);
        }
        let names: Vec<String> = names.iter().map(String::from).collect();
        let registered: Vec<String> = registered.iter().map(String::from).collect();
        let result = sqlx::query!(
            "DELETE FROM scheduled_jobs WHERE job_name = ANY($1) AND NOT (job_name = ANY($2))",
            names.as_slice(),
            registered.as_slice()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected())
    }

    pub async fn find_job(&self, job_name: &JobName) -> SchedulerResult<Option<ScheduledJob>> {
        let row = sqlx::query!(
            r#"
            SELECT id, job_name, schedule, enabled, last_run, next_run, last_status, last_error,
                   last_message, last_instance_id, run_count, created_at, updated_at
            FROM scheduled_jobs
            WHERE job_name = $1
            "#,
            job_name as _
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(row.map(|row| scheduled_job!(row)))
    }

    pub async fn list_jobs(&self) -> SchedulerResult<Vec<ScheduledJob>> {
        let rows = sqlx::query!(
            r#"
            SELECT id, job_name, schedule, enabled, last_run, next_run, last_status, last_error,
                   last_message, last_instance_id, run_count, created_at, updated_at
            FROM scheduled_jobs
            ORDER BY job_name
            "#
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| scheduled_job!(row)).collect())
    }

    pub async fn list_enabled_jobs(&self) -> SchedulerResult<Vec<ScheduledJob>> {
        let rows = sqlx::query!(
            r#"
            SELECT id, job_name, schedule, enabled, last_run, next_run, last_status, last_error,
                   last_message, last_instance_id, run_count, created_at, updated_at
            FROM scheduled_jobs
            WHERE enabled = true
            ORDER BY job_name
            "#
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| scheduled_job!(row)).collect())
    }

    pub async fn update_job_execution(
        &self,
        job_name: &JobName,
        record: JobRunRecord<'_>,
    ) -> SchedulerResult<()> {
        let JobRunRecord {
            status,
            error,
            message,
            next_run,
            instance_id,
        } = record;
        let now = Utc::now();
        let status_str = status.as_str();

        sqlx::query!(
            r#"
            UPDATE scheduled_jobs
            SET last_run = $1,
                last_status = $2,
                last_error = $3,
                next_run = $4,
                last_instance_id = $5,
                updated_at = $6,
                last_message = COALESCE($8, last_message),
                run_count = run_count + 1
            WHERE job_name = $7
            "#,
            now,
            status_str,
            error,
            next_run,
            instance_id as _,
            now,
            job_name as _,
            message
        )
        .execute(&*self.write_pool)
        .await?;

        Ok(())
    }

    pub async fn list_recent_runs(&self, limit: i64) -> SchedulerResult<Vec<ScheduledJob>> {
        let rows = sqlx::query!(
            r#"
            SELECT id, job_name, schedule, enabled, last_run, next_run, last_status, last_error,
                   last_message, last_instance_id, run_count, created_at, updated_at
            FROM scheduled_jobs
            WHERE last_run IS NOT NULL
            ORDER BY last_run DESC
            LIMIT $1
            "#,
            limit
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| scheduled_job!(row)).collect())
    }

    pub async fn set_enabled(&self, job_name: &JobName, enabled: bool) -> SchedulerResult<()> {
        sqlx::query!(
            "UPDATE scheduled_jobs SET enabled = $1, updated_at = NOW() WHERE job_name = $2",
            enabled,
            job_name as _,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }
}
