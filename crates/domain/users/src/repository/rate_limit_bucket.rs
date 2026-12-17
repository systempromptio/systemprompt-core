//! Persistence for `user_rate_limit_buckets`: the replica-shared counters
//! behind the global per-user HTTP rate limit.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::UserId;

use crate::error::Result;

/// A count of hits on one `(user, scope, window)` bucket: the delta a replica
/// adds, or the bucket's total after the add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateLimitHits {
    pub user_id: UserId,
    pub scope: String,
    pub window_start: DateTime<Utc>,
    pub hits: i64,
}

#[derive(Clone, Debug)]
pub struct UserRateLimitBucketRepository {
    write_pool: Arc<PgPool>,
}

impl UserRateLimitBucketRepository {
    pub fn new(db: &DbPool) -> Self {
        let write_pool = db.write_pool();
        Self { write_pool }
    }

    pub async fn add_hits(&self, deltas: &[RateLimitHits]) -> Result<Vec<RateLimitHits>> {
        if deltas.is_empty() {
            return Ok(Vec::new());
        }
        let user_ids: Vec<String> = deltas
            .iter()
            .map(|d| d.user_id.as_str().to_owned())
            .collect();
        let scopes: Vec<String> = deltas.iter().map(|d| d.scope.clone()).collect();
        let windows: Vec<DateTime<Utc>> = deltas.iter().map(|d| d.window_start).collect();
        let hits: Vec<i64> = deltas.iter().map(|d| d.hits).collect();
        let rows = sqlx::query!(
            r#"
            INSERT INTO user_rate_limit_buckets (user_id, scope, window_start, hits)
            SELECT * FROM UNNEST($1::varchar[], $2::text[], $3::timestamptz[], $4::bigint[])
            ON CONFLICT (user_id, scope, window_start)
            DO UPDATE SET hits = user_rate_limit_buckets.hits + EXCLUDED.hits
            RETURNING user_id, scope, window_start, hits
            "#,
            &user_ids,
            &scopes,
            &windows,
            &hits,
        )
        .fetch_all(&*self.write_pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| RateLimitHits {
                user_id: UserId::new(row.user_id),
                scope: row.scope,
                window_start: row.window_start,
                hits: row.hits,
            })
            .collect())
    }

    pub async fn prune(&self, before: DateTime<Utc>) -> Result<u64> {
        let result = sqlx::query!(
            r#"DELETE FROM user_rate_limit_buckets WHERE window_start < $1"#,
            before,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected())
    }
}
