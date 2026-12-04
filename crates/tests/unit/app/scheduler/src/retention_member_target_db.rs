//! A retention target whose table a member owns is pruned through that
//! member's purge with the window from `profile.retention`: core ships no
//! `secret_audit_log`, so with no member purging it a stale row survives,
//! and with one contributing `RetentionDecl::Purge` the stale row goes past
//! `retention.secret_audit_log_days` and the fresh one stays.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_database::DbPool;
use systemprompt_extension::{RetentionDecl, RetentionTarget};
use systemprompt_scheduler::JobRunReport;
use systemprompt_test_fixtures::{test_database_url, test_db_pool};
use systemprompt_traits::{JobContext, ProviderError, ProviderResult, RetentionPurge};

use crate::test_extension::{app_over, retention_job, run_admitted_job};

const STALE_DAYS: i32 = 4000;

struct SecretAuditPurge;

#[async_trait]
impl RetentionPurge for SecretAuditPurge {
    fn table(&self) -> &'static str {
        RetentionTarget::SecretAuditLog.table()
    }

    async fn purge_before(
        &self,
        ctx: &JobContext,
        cutoff: DateTime<Utc>,
        batch: i64,
    ) -> ProviderResult<u64> {
        let db = Arc::clone(ctx.get::<DbPool>()?);
        let deleted = sqlx::query(
            "DELETE FROM secret_audit_log WHERE ctid = ANY(ARRAY(SELECT ctid FROM \
             secret_audit_log WHERE created_at < $1 LIMIT $2))",
        )
        .bind(cutoff)
        .bind(batch)
        .execute(&*db.write_pool())
        .await
        .map_err(|e| ProviderError::Internal(Box::new(e)))?;
        Ok(deleted.rows_affected())
    }
}

async fn run(url: &str, with_owner: bool) -> JobRunReport {
    let mut members = systemprompt_test_fixtures::fixture_core_members();
    if with_owner {
        members.push(Box::new(systemprompt_test_fixtures::Probe::new(
            "secret-audit-owner",
            |c| {
                c.retention(RetentionDecl::Purge(Arc::new(SecretAuditPurge)));
            },
        )));
    }
    let (app, schedule) = app_over(
        url,
        systemprompt_test_fixtures::fixture_admitted_of(members),
    )
    .await;
    run_admitted_job(app, schedule, retention_job(true, &[])).await
}

async fn seed(pool: &sqlx::PgPool, id: &str, days_ago: i32) {
    sqlx::query(
        "INSERT INTO secret_audit_log (id, created_at) \
         VALUES ($1, NOW() - make_interval(days => $2))",
    )
    .bind(id)
    .bind(days_ago)
    .execute(pool)
    .await
    .expect("seed secret_audit_log");
}

async fn exists(pool: &sqlx::PgPool, id: &str) -> bool {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM secret_audit_log WHERE id = $1)")
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("probe secret_audit_log")
}

#[tokio::test]
async fn a_member_owned_target_is_pruned_only_through_its_owners_purge() {
    let url = test_database_url();
    let pool = test_db_pool().await;
    let pg = pool.write_pool();
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS secret_audit_log (id TEXT PRIMARY KEY, \
         created_at TIMESTAMPTZ NOT NULL DEFAULT NOW())",
    )
    .execute(&*pg)
    .await
    .expect("the member's table");
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let stale = format!("audit_old_{suffix}");
    let fresh = format!("audit_fresh_{suffix}");
    seed(&pg, &stale, STALE_DAYS).await;
    seed(&pg, &fresh, 0).await;

    let result = run(&url, false).await;
    assert!(result.success, "{:?}", result.message);
    assert!(
        exists(&pg, &stale).await,
        "with no member purging the table, the target is not pruned"
    );

    let result = run(&url, true).await;
    assert!(result.success, "{:?}", result.message);
    assert!(
        !exists(&pg, &stale).await,
        "the owner's purge deletes the stale row"
    );
    assert!(exists(&pg, &fresh).await, "a row inside the window stays");

    sqlx::query("DELETE FROM secret_audit_log WHERE id LIKE $1")
        .bind(format!("audit_%_{suffix}"))
        .execute(&*pg)
        .await
        .ok();
}
