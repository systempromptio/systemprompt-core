//! [`ScheduleRepository`]: the `session_schedules` queries.
//!
//! Every read and write an owner asks for is keyed by the schedule and its
//! owner together, so another user's schedule is never found. The fire job
//! reads due schedules across owners and claims one by moving its
//! `next_fire_at` on, which only one claimant can do for a given instant.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::pool::PoolConnection;
use sqlx::{PgPool, Postgres};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{AgentName, ScheduledJobId, UserId};

use super::error::ScheduleResult;
use super::rows::{FireRecord, ScheduleDefinition, ScheduleRow};

macro_rules! schedule_row {
    ($row:expr) => {{
        let row = $row;
        ScheduleRow {
            id: row.id,
            user_id: row.user_id,
            name: row.name,
            agent_name: AgentName::new(row.agent_name),
            prompt: row.prompt,
            workspace: row.workspace,
            cron: row.cron,
            time_zone: row.time_zone,
            model: row.model,
            pause_reason: row.pause_reason,
            failures: row.failures,
            next_fire_at: row.next_fire_at,
            last_fired_at: row.last_fired_at,
            created_at: row.created_at,
        }
    }};
}

#[derive(Debug, Clone)]
pub struct ScheduleRepository {
    pool: Arc<PgPool>,
}

impl ScheduleRepository {
    #[must_use]
    pub fn new(db: &DbPool) -> Self {
        Self {
            pool: db.write_pool(),
        }
    }

    pub(super) async fn connection(&self) -> ScheduleResult<PoolConnection<Postgres>> {
        Ok(self.pool.acquire().await?)
    }

    pub async fn insert_schedule(
        &self,
        id: &ScheduledJobId,
        owner: &UserId,
        definition: ScheduleDefinition<'_>,
    ) -> ScheduleResult<()> {
        sqlx::query!(
            r#"
            INSERT INTO session_schedules
                (id, user_id, name, agent_name, prompt, workspace, cron, next_fire_at,
                 time_zone, model)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            "#,
            id as _,
            owner as _,
            definition.name,
            definition.agent.as_str(),
            definition.prompt,
            definition.workspace,
            definition.cron,
            definition.next_fire_at,
            definition.time_zone,
            definition.model,
        )
        .execute(&*self.pool)
        .await?;
        Ok(())
    }

    pub async fn find_owned_schedule(
        &self,
        id: &ScheduledJobId,
        owner: &UserId,
    ) -> ScheduleResult<Option<ScheduleRow>> {
        let row = sqlx::query!(
            r#"
            SELECT id AS "id: ScheduledJobId", user_id AS "user_id: UserId", name, agent_name,
                   prompt, workspace, cron, time_zone, model, pause_reason, failures,
                   next_fire_at, last_fired_at, created_at
            FROM session_schedules
            WHERE id = $1 AND user_id = $2
            "#,
            id as _,
            owner as _,
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(row.map(|row| schedule_row!(row)))
    }

    pub async fn list_owned_schedules(
        &self,
        owner: &UserId,
        after: Option<(DateTime<Utc>, &str)>,
        limit: i64,
    ) -> ScheduleResult<Vec<ScheduleRow>> {
        let (after_at, after_id) = after.unzip();
        let rows = sqlx::query!(
            r#"
            SELECT id AS "id: ScheduledJobId", user_id AS "user_id: UserId", name, agent_name,
                   prompt, workspace, cron, time_zone, model, pause_reason, failures,
                   next_fire_at, last_fired_at, created_at
            FROM session_schedules
            WHERE user_id = $1
              AND ($2::timestamptz IS NULL OR (created_at, id) > ($2::timestamptz, $3::text))
            ORDER BY created_at, id
            LIMIT $4
            "#,
            owner as _,
            after_at,
            after_id,
            limit,
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| schedule_row!(row)).collect())
    }

    pub async fn list_due_schedules(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> ScheduleResult<Vec<ScheduleRow>> {
        let rows = sqlx::query!(
            r#"
            SELECT id AS "id: ScheduledJobId", user_id AS "user_id: UserId", name, agent_name,
                   prompt, workspace, cron, time_zone, model, pause_reason, failures,
                   next_fire_at, last_fired_at, created_at
            FROM session_schedules
            WHERE pause_reason IS NULL AND next_fire_at <= $1
            ORDER BY next_fire_at
            LIMIT $2
            "#,
            now,
            limit,
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(|row| schedule_row!(row)).collect())
    }

    pub async fn update_claimed_fire(
        &self,
        id: &ScheduledJobId,
        due: DateTime<Utc>,
        next_fire_at: Option<DateTime<Utc>>,
    ) -> ScheduleResult<bool> {
        let claimed = sqlx::query!(
            r#"
            UPDATE session_schedules SET next_fire_at = $3, updated_at = NOW()
            WHERE id = $1 AND next_fire_at = $2 AND pause_reason IS NULL
            "#,
            id as _,
            due,
            next_fire_at,
        )
        .execute(&*self.pool)
        .await?;
        Ok(claimed.rows_affected() == 1)
    }

    pub async fn update_fired(
        &self,
        id: &ScheduledJobId,
        fire: FireRecord<'_>,
    ) -> ScheduleResult<()> {
        sqlx::query!(
            r#"
            UPDATE session_schedules
            SET last_fired_at = $2, failures = $3, pause_reason = $4,
                next_fire_at = CASE WHEN $4::text IS NULL THEN next_fire_at END,
                updated_at = NOW()
            WHERE id = $1
            "#,
            id as _,
            fire.fired_at,
            fire.failures,
            fire.pause_reason,
        )
        .execute(&*self.pool)
        .await?;
        Ok(())
    }

    pub async fn update_paused(
        &self,
        id: &ScheduledJobId,
        owner: &UserId,
        pause_reason: Option<&str>,
        next_fire_at: Option<DateTime<Utc>>,
    ) -> ScheduleResult<bool> {
        let updated = sqlx::query!(
            r#"
            UPDATE session_schedules
            SET pause_reason = $3, failures = 0, next_fire_at = $4, updated_at = NOW()
            WHERE id = $1 AND user_id = $2
            "#,
            id as _,
            owner as _,
            pause_reason,
            next_fire_at,
        )
        .execute(&*self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    pub async fn update_definition(
        &self,
        id: &ScheduledJobId,
        owner: &UserId,
        definition: ScheduleDefinition<'_>,
    ) -> ScheduleResult<bool> {
        let updated = sqlx::query!(
            r#"
            UPDATE session_schedules
            SET name = $3, agent_name = $4, prompt = $5, workspace = $6, cron = $7,
                next_fire_at = $8, time_zone = $9, model = $10, updated_at = NOW()
            WHERE id = $1 AND user_id = $2
            "#,
            id as _,
            owner as _,
            definition.name,
            definition.agent.as_str(),
            definition.prompt,
            definition.workspace,
            definition.cron,
            definition.next_fire_at,
            definition.time_zone,
            definition.model,
        )
        .execute(&*self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    pub async fn delete_schedule(
        &self,
        id: &ScheduledJobId,
        owner: &UserId,
    ) -> ScheduleResult<bool> {
        let deleted = sqlx::query!(
            r#"DELETE FROM session_schedules WHERE id = $1 AND user_id = $2"#,
            id as _,
            owner as _,
        )
        .execute(&*self.pool)
        .await?;
        Ok(deleted.rows_affected() == 1)
    }
}
