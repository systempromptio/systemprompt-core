//! Persistence for active bridge sessions (one row per running bridge process).
//!
//! Rows are upserted by the bridge on each heartbeat tick and consumed by
//! product surfaces (CLI `admin bridge list`, dashboards) via
//! [`BridgeSessionRepository::list_active`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{SessionId, UserId};
use systemprompt_models::bridge::instance::BridgeState;

use crate::error::OauthResult;

#[derive(Clone, Debug)]
pub struct BridgeSessionRepository {
    write_pool: Arc<PgPool>,
}

#[derive(Debug, Clone)]
pub struct UpsertBridgeSession {
    pub session_id: SessionId,
    pub user_id: UserId,
    pub bridge_version: String,
    pub os: String,
    pub hostname: String,
    pub last_activity_at: Option<DateTime<Utc>>,
    pub forwarded_total: i64,
    pub tokens_in_total: i64,
    pub tokens_out_total: i64,
    pub release_version: Option<String>,
    pub state: Option<BridgeState>,
}

#[derive(Debug, Clone)]
pub struct BridgeSessionRow {
    pub session_id: SessionId,
    pub user_id: UserId,
    pub bridge_version: String,
    pub os: String,
    pub hostname: String,
    pub started_at: DateTime<Utc>,
    pub last_heartbeat_at: DateTime<Utc>,
    pub last_activity_at: Option<DateTime<Utc>>,
    pub forwarded_total: i64,
    pub tokens_in_total: i64,
    pub tokens_out_total: i64,
    pub release_version: Option<String>,
    pub state: Option<BridgeState>,
}

impl BridgeSessionRepository {
    pub fn new(db: &DbPool) -> Self {
        Self {
            write_pool: db.write_pool(),
        }
    }

    pub async fn upsert(&self, params: UpsertBridgeSession) -> OauthResult<()> {
        sqlx::query!(
            r#"
            INSERT INTO bridge_sessions (
                session_id, user_id, bridge_version, os, hostname,
                last_heartbeat_at, last_activity_at,
                forwarded_total, tokens_in_total, tokens_out_total,
                release_version, state
            )
            VALUES ($1, $2, $3, $4, $5, NOW(), $6, $7, $8, $9, $10, $11)
            ON CONFLICT (session_id) DO UPDATE SET
                last_heartbeat_at = NOW(),
                last_activity_at = COALESCE(EXCLUDED.last_activity_at, bridge_sessions.last_activity_at),
                bridge_version = EXCLUDED.bridge_version,
                os = EXCLUDED.os,
                hostname = EXCLUDED.hostname,
                forwarded_total = EXCLUDED.forwarded_total,
                tokens_in_total = EXCLUDED.tokens_in_total,
                tokens_out_total = EXCLUDED.tokens_out_total,
                release_version = EXCLUDED.release_version,
                state = EXCLUDED.state
            "#,
            params.session_id as _,
            params.user_id as _,
            params.bridge_version,
            params.os,
            params.hostname,
            params.last_activity_at,
            params.forwarded_total,
            params.tokens_in_total,
            params.tokens_out_total,
            params.release_version,
            params.state.map(BridgeState::as_str),
        )
        .execute(self.write_pool.as_ref())
        .await?;
        Ok(())
    }

    pub async fn list_active(&self, within: Duration) -> OauthResult<Vec<BridgeSessionRow>> {
        let cutoff_seconds = i64::try_from(within.as_secs()).unwrap_or(i64::MAX) as f64;
        let rows = sqlx::query_as!(
            BridgeSessionRow,
            r#"
            SELECT session_id as "session_id: SessionId",
                   user_id as "user_id: UserId",
                   bridge_version, os, hostname,
                   started_at, last_heartbeat_at, last_activity_at,
                   forwarded_total, tokens_in_total, tokens_out_total,
                   release_version, state as "state: BridgeState"
            FROM bridge_sessions
            WHERE last_heartbeat_at > NOW() - make_interval(secs => $1::double precision)
            ORDER BY last_heartbeat_at DESC
            "#,
            cutoff_seconds,
        )
        .fetch_all(self.write_pool.as_ref())
        .await?;

        Ok(rows)
    }

    pub async fn list(&self, user_ids: Option<&[UserId]>) -> OauthResult<Vec<BridgeSessionRow>> {
        let rows = sqlx::query_as!(
            BridgeSessionRow,
            r#"
            SELECT session_id as "session_id: SessionId",
                   user_id as "user_id: UserId",
                   bridge_version, os, hostname,
                   started_at, last_heartbeat_at, last_activity_at,
                   forwarded_total, tokens_in_total, tokens_out_total,
                   release_version, state as "state: BridgeState"
            FROM bridge_sessions
            WHERE $1::text[] IS NULL OR user_id = ANY($1)
            ORDER BY last_heartbeat_at DESC
            "#,
            user_ids as _,
        )
        .fetch_all(self.write_pool.as_ref())
        .await?;

        Ok(rows)
    }

    pub async fn list_active_for_user(
        &self,
        user_id: &UserId,
        within: Duration,
    ) -> OauthResult<Vec<BridgeSessionRow>> {
        let cutoff_seconds = i64::try_from(within.as_secs()).unwrap_or(i64::MAX) as f64;
        let rows = sqlx::query_as!(
            BridgeSessionRow,
            r#"
            SELECT session_id as "session_id: SessionId",
                   user_id as "user_id: UserId",
                   bridge_version, os, hostname,
                   started_at, last_heartbeat_at, last_activity_at,
                   forwarded_total, tokens_in_total, tokens_out_total,
                   release_version, state as "state: BridgeState"
            FROM bridge_sessions
            WHERE user_id = $1
              AND last_heartbeat_at > NOW() - make_interval(secs => $2::double precision)
            ORDER BY last_heartbeat_at DESC
            "#,
            user_id as _,
            cutoff_seconds,
        )
        .fetch_all(self.write_pool.as_ref())
        .await?;

        Ok(rows)
    }

    pub async fn delete_stale(&self, older_than: Duration) -> OauthResult<u64> {
        let cutoff_seconds = i64::try_from(older_than.as_secs()).unwrap_or(i64::MAX) as f64;
        let result = sqlx::query!(
            r#"
            DELETE FROM bridge_sessions
            WHERE last_heartbeat_at < NOW() - make_interval(secs => $1::double precision)
            "#,
            cutoff_seconds,
        )
        .execute(self.write_pool.as_ref())
        .await?;
        Ok(result.rows_affected())
    }
}
