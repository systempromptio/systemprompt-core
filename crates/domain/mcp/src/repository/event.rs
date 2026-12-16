//! The event log a hosted MCP server replays to `events/stream` subscribers
//! (`mcp_events`).
//!
//! `seq` is the cursor. Publishing takes a transaction-scoped advisory lock
//! per server, so rows of one server commit in `seq` order and a reader that
//! has passed a position never misses a row that commits behind it. The same
//! transaction notifies [`MCP_EVENTS_CHANNEL`] with the server's name, which
//! is what wakes that server's open streams.
//!
//! A publisher names each event with a key. A key already stored for the
//! server and event type returns that row unchanged and wakes nothing, for as
//! long as the row is retained. An event whose `data` serialises past
//! [`MAX_EVENT_DATA_BYTES`] is refused.
//!
//! A read is scoped to one server and event type, and returns only rows
//! addressed to everyone or to the reading user.
//!
//! `seq` is shared by every event type, so retention records the highest
//! `seq` it deleted per server and type (`mcp_event_retention`); a stream is
//! truncated only when an event of its own type after its cursor was deleted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use sqlx::{PgPool, Postgres, Transaction};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{McpEventId, McpEventKey, McpServerId, UserId};
use systemprompt_models::mcp::{EventAudience, MAX_EVENT_DATA_BYTES, ToolsetEvent};

use crate::error::{McpDomainError, McpDomainResult};

pub const MCP_EVENTS_CHANNEL: &str = "mcp_events";

/// One read of the log: a server's events of one type after a cursor, as one
/// user may see them.
#[derive(Debug, Clone, Copy)]
pub struct EventRead<'a> {
    pub server: &'a McpServerId,
    pub name: &'a str,
    pub user: Option<&'a UserId>,
    pub after: i64,
    pub limit: i64,
}

// JSON: toolset-owned event payload, stored as a JSONB object
fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(data) => data,
        _ => Map::new(),
    }
}

fn audience_of(user: Option<String>) -> EventAudience {
    user.map_or(EventAudience::Everyone, |user| {
        EventAudience::User(UserId::new(user))
    })
}

/// One event to publish: its type, the key its publisher names it by, who may
/// receive it and its payload.
#[derive(Debug, Clone)]
pub struct NewEvent<'a> {
    pub name: &'a str,
    pub key: &'a McpEventKey,
    pub audience: &'a EventAudience,
    pub data: Map<String, Value>, // JSON: toolset-owned payload matching the type's payload schema
}

#[derive(Debug, Clone)]
pub struct McpEventRepository {
    pool: Arc<PgPool>,
    write_pool: Arc<PgPool>,
}

impl McpEventRepository {
    pub fn new(db: &DbPool) -> Self {
        Self {
            pool: db.pool(),
            write_pool: db.write_pool(),
        }
    }

    pub async fn publish(
        &self,
        server: &McpServerId,
        event: NewEvent<'_>,
    ) -> McpDomainResult<ToolsetEvent> {
        let NewEvent {
            name,
            key,
            audience,
            data,
        } = event;
        let payload = Value::Object(data);
        let size = serde_json::to_vec(&payload)?.len();
        if size > MAX_EVENT_DATA_BYTES {
            return Err(McpDomainError::EventTooLarge {
                name: name.to_owned(),
                size,
                max: MAX_EVENT_DATA_BYTES,
            });
        }
        let id = McpEventId::generate();
        let mut tx = self.write_pool.begin().await?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            server.as_str()
        )
        .execute(&mut *tx)
        .await?;
        let inserted = sqlx::query!(
            r#"
            INSERT INTO mcp_events (event_id, server_name, name, event_key, audience_user_id, data)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (server_name, name, event_key) DO NOTHING
            RETURNING seq, occurred_at
            "#,
            id.as_str(),
            server.as_str(),
            name,
            key.as_str(),
            audience.user().map(UserId::as_str),
            &payload
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = inserted else {
            let stored = Self::stored(&mut tx, server, name, key).await?;
            tx.commit().await?;
            return Ok(stored);
        };
        sqlx::query!(
            "SELECT pg_notify($1, $2)",
            MCP_EVENTS_CHANNEL,
            server.as_str()
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(ToolsetEvent {
            id,
            cursor: row.seq,
            name: name.to_owned(),
            audience: audience.clone(),
            occurred_at: row.occurred_at,
            data: object(payload),
        })
    }

    async fn stored(
        tx: &mut Transaction<'_, Postgres>,
        server: &McpServerId,
        name: &str,
        key: &McpEventKey,
    ) -> McpDomainResult<ToolsetEvent> {
        let stored = sqlx::query!(
            r#"
                SELECT seq, event_id, audience_user_id, data, occurred_at
                FROM mcp_events
                WHERE server_name = $1 AND name = $2 AND event_key = $3
                "#,
            server.as_str(),
            name,
            key.as_str()
        )
        .fetch_one(&mut **tx)
        .await?;
        Ok(ToolsetEvent {
            id: McpEventId::new(stored.event_id),
            cursor: stored.seq,
            name: name.to_owned(),
            audience: audience_of(stored.audience_user_id),
            occurred_at: stored.occurred_at,
            data: object(stored.data),
        })
    }

    pub async fn list_after(&self, read: EventRead<'_>) -> McpDomainResult<Vec<ToolsetEvent>> {
        let rows = sqlx::query!(
            r#"
            SELECT seq, event_id, name, audience_user_id, data, occurred_at
            FROM mcp_events
            WHERE server_name = $1
              AND name = $2
              AND seq > $3
              AND (audience_user_id IS NULL OR audience_user_id = $4)
            ORDER BY seq
            LIMIT $5
            "#,
            read.server.as_str(),
            read.name,
            read.after,
            read.user.map(UserId::as_str),
            read.limit
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| ToolsetEvent {
                id: McpEventId::new(row.event_id),
                cursor: row.seq,
                name: row.name,
                audience: audience_of(row.audience_user_id),
                occurred_at: row.occurred_at,
                data: object(row.data),
            })
            .collect())
    }

    pub async fn head(&self, server: &McpServerId) -> McpDomainResult<i64> {
        let head = sqlx::query_scalar!(
            r#"SELECT COALESCE(MAX(seq), 0) AS "head!" FROM mcp_events WHERE server_name = $1"#,
            server.as_str()
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(head)
    }

    pub async fn skipped_before(
        &self,
        server: &McpServerId,
        name: &str,
        after: i64,
        not_before: DateTime<Utc>,
    ) -> McpDomainResult<Option<i64>> {
        let last = sqlx::query_scalar!(
            r#"
            SELECT MAX(seq) FROM mcp_events
            WHERE server_name = $1 AND name = $2 AND seq > $3 AND occurred_at < $4
            "#,
            server.as_str(),
            name,
            after,
            not_before
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(last)
    }

    pub async fn purged_after(
        &self,
        server: &McpServerId,
        name: &str,
        after: i64,
    ) -> McpDomainResult<bool> {
        let purged = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM mcp_event_retention
                WHERE server_name = $1 AND name = $2 AND purged_through > $3
            ) AS "purged!"
            "#,
            server.as_str(),
            name,
            after
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(purged)
    }

    pub async fn delete_older_than(&self, cutoff: DateTime<Utc>) -> McpDomainResult<u64> {
        let deleted = sqlx::query_scalar!(
            r#"
            WITH gone AS (
                DELETE FROM mcp_events
                WHERE seq IN (
                    SELECT seq FROM mcp_events WHERE occurred_at < $1 ORDER BY seq LIMIT 10000
                )
                RETURNING server_name, name, seq
            ), marked AS (
                INSERT INTO mcp_event_retention (server_name, name, purged_through)
                SELECT server_name, name, MAX(seq) FROM gone GROUP BY server_name, name
                ON CONFLICT (server_name, name) DO UPDATE
                SET purged_through = GREATEST(
                    mcp_event_retention.purged_through,
                    EXCLUDED.purged_through
                )
            )
            SELECT COUNT(*) AS "deleted!" FROM gone
            "#,
            cutoff
        )
        .fetch_one(&*self.write_pool)
        .await?;
        Ok(u64::try_from(deleted).unwrap_or(0))
    }
}
