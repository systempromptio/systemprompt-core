//! The age-based purge of `user_sessions` the retention job dispatches to.
//!
//! A row goes once both its last activity and its expiry are before the
//! cutoff, so a session a client can still present is never deleted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::Result;

pub(super) async fn purge_before(pool: &PgPool, cutoff: DateTime<Utc>, batch: i64) -> Result<u64> {
    let deleted = sqlx::query!(
        "DELETE FROM user_sessions WHERE ctid = ANY(ARRAY(SELECT ctid FROM user_sessions WHERE \
         last_activity_at < $1 AND (expires_at IS NULL OR expires_at < $1) LIMIT $2))",
        cutoff,
        batch
    )
    .execute(pool)
    .await?;
    Ok(deleted.rows_affected())
}
