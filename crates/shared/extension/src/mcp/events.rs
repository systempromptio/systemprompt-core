//! The MCP Events (SEP-3415) store the toolset host serves `events/stream`
//! from, and the publisher a toolset publishes through.
//!
//! [`McpEventStore`] is the event log of every hosted server: publishing an
//! event under its key (a key already stored returns that event and wakes
//! nothing), reading a server's events of one type after a cursor as one user
//! may see them, the log's head and oldest positions, and the wake signal a
//! server's streams wait on between heartbeats. The `mcp` member implements
//! it over `mcp_events` and provides it as [`DynMcpEventStore`]; a host
//! whose composition lacks it serves no event streams.
//!
//! [`McpEventPublisher`] binds the store to one server, so a toolset can
//! publish from any process that shares the database.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use systemprompt_identifiers::{McpEventKey, McpServerId, UserId};
use systemprompt_models::mcp::{EventAudience, ToolsetEvent};
use systemprompt_traits::{BackgroundTasks, BoxedSource};
use tokio::sync::watch;

#[derive(Debug, thiserror::Error)]
pub enum McpEventStoreError {
    #[error("event '{name}' data is {size} bytes when serialised; the limit is {max}")]
    TooLarge {
        name: String,
        size: usize,
        max: usize,
    },
    #[error("the MCP event store failed: {0}")]
    Store(#[source] BoxedSource),
}

pub type McpEventStoreResult<T> = Result<T, McpEventStoreError>;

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

/// One event to publish: its type, the key its publisher names it by, who may
/// receive it and its payload.
#[derive(Debug, Clone)]
pub struct NewEvent<'a> {
    pub name: &'a str,
    pub key: &'a McpEventKey,
    pub audience: &'a EventAudience,
    pub data: Map<String, Value>, // JSON: toolset-owned payload matching the type's payload schema
}

/// The event log hosted MCP servers publish to and stream from.
///
/// `wake` is a
/// counter bumped each time a server publishes, and on every reconnect of the
/// listener behind it, run on the given tasks until shutdown.
///
/// `#[async_trait]` because the store is held as `Arc<dyn McpEventStore>`.
#[async_trait]
pub trait McpEventStore: Send + Sync + std::fmt::Debug {
    async fn publish(
        &self,
        server: &McpServerId,
        event: NewEvent<'_>,
    ) -> McpEventStoreResult<ToolsetEvent>;

    async fn list_after(&self, read: EventRead<'_>) -> McpEventStoreResult<Vec<ToolsetEvent>>;

    async fn head(&self, server: &McpServerId) -> McpEventStoreResult<i64>;

    async fn oldest(&self, server: &McpServerId) -> McpEventStoreResult<Option<i64>>;

    async fn skipped_before(
        &self,
        server: &McpServerId,
        name: &str,
        after: i64,
        not_before: DateTime<Utc>,
    ) -> McpEventStoreResult<Option<i64>>;

    fn wake(&self, server: &McpServerId, tasks: &BackgroundTasks) -> watch::Receiver<u64>;
}

pub type DynMcpEventStore = Arc<dyn McpEventStore>;

/// Publishes one server's events into the log its streams read.
#[derive(Debug, Clone)]
pub struct McpEventPublisher {
    store: DynMcpEventStore,
    server: McpServerId,
}

impl McpEventPublisher {
    #[must_use]
    pub const fn new(store: DynMcpEventStore, server: McpServerId) -> Self {
        Self { store, server }
    }

    pub async fn publish(
        &self,
        name: &str,
        key: &McpEventKey,
        audience: &EventAudience,
        // JSON: toolset-owned payload matching the type's payload schema
        data: Map<String, Value>,
    ) -> McpEventStoreResult<ToolsetEvent> {
        self.store
            .publish(
                &self.server,
                NewEvent {
                    name,
                    key,
                    audience,
                    data,
                },
            )
            .await
    }
}
