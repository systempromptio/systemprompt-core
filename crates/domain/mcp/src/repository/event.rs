//! The event log a hosted MCP server replays to `events/stream` subscribers
//! (`mcp_events`).
//!
//! `seq` is the cursor. Publishing takes a transaction-scoped advisory lock
//! per server, so rows of one server commit in `seq` order and a reader that
//! has passed a position never misses a row that commits behind it. The same
//! transaction notifies [`MCP_EVENTS_CHANNEL`] with the server's name, which
//! is what wakes that server's open streams.
//!
//! A read is scoped to one server and event type, and returns only rows
//! addressed to everyone or to the reading user.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{McpEventId, McpServerId, UserId};
use systemprompt_models::mcp::{EventAudience, ToolsetEvent};

use crate::error::McpDomainResult;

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
        name: &str,
        audience: &EventAudience,
        // JSON: toolset-owned payload matching the type's payload schema
        data: Map<String, Value>,
    ) -> McpDomainResult<ToolsetEvent> {
        let id = McpEventId::generate();
        let payload = Value::Object(data.clone());
        let mut tx = self.write_pool.begin().await?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            server.as_str()
        )
        .execute(&mut *tx)
        .await?;
        let row = sqlx::query!(
            r#"
            INSERT INTO mcp_events (event_id, server_name, name, audience_user_id, data)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING seq, occurred_at
            "#,
            id.as_str(),
            server.as_str(),
            name,
            audience.user().map(UserId::as_str),
            payload
        )
        .fetch_one(&mut *tx)
        .await?;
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
            data,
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
                audience: row
                    .audience_user_id
                    .map_or(EventAudience::Everyone, |user| {
                        EventAudience::User(UserId::new(user))
                    }),
                occurred_at: row.occurred_at,
                data: match row.data {
                    Value::Object(data) => data,
                    _ => Map::new(),
                },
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

    pub async fn oldest(&self, server: &McpServerId) -> McpDomainResult<Option<i64>> {
        let oldest = sqlx::query_scalar!(
            "SELECT MIN(seq) FROM mcp_events WHERE server_name = $1",
            server.as_str()
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(oldest)
    }

    pub async fn delete_older_than(&self, cutoff: DateTime<Utc>) -> McpDomainResult<u64> {
        let deleted = sqlx::query!(
            r#"
            DELETE FROM mcp_events
            WHERE seq IN (
                SELECT seq FROM mcp_events WHERE occurred_at < $1 ORDER BY seq LIMIT 10000
            )
            "#,
            cutoff
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(deleted.rows_affected())
    }
}
