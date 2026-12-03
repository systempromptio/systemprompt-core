//! [`McpEventRepository`] as the `mcp` member's [`McpEventStore`]: the
//! toolset host streams from it and a toolset publishes through it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_extension::mcp::{
    EventRead, McpEventStore, McpEventStoreError, McpEventStoreResult, NewEvent,
};
use systemprompt_identifiers::McpServerId;
use systemprompt_models::mcp::ToolsetEvent;
use systemprompt_traits::BackgroundTasks;
use tokio::sync::watch;

use super::event::McpEventRepository;
use crate::error::McpDomainError;

fn store_error(error: McpDomainError) -> McpEventStoreError {
    match error {
        McpDomainError::EventTooLarge { name, size, max } => {
            McpEventStoreError::TooLarge { name, size, max }
        },
        other => McpEventStoreError::Store(Box::new(other)),
    }
}

#[async_trait]
impl McpEventStore for McpEventRepository {
    async fn publish(
        &self,
        server: &McpServerId,
        event: NewEvent<'_>,
    ) -> McpEventStoreResult<ToolsetEvent> {
        Self::publish(self, server, event)
            .await
            .map_err(store_error)
    }

    async fn list_after(&self, read: EventRead<'_>) -> McpEventStoreResult<Vec<ToolsetEvent>> {
        Self::list_after(self, read).await.map_err(store_error)
    }

    async fn head(&self, server: &McpServerId) -> McpEventStoreResult<i64> {
        Self::head(self, server).await.map_err(store_error)
    }

    async fn oldest(&self, server: &McpServerId) -> McpEventStoreResult<Option<i64>> {
        Self::oldest(self, server).await.map_err(store_error)
    }

    async fn skipped_before(
        &self,
        server: &McpServerId,
        name: &str,
        after: i64,
        not_before: DateTime<Utc>,
    ) -> McpEventStoreResult<Option<i64>> {
        Self::skipped_before(self, server, name, after, not_before)
            .await
            .map_err(store_error)
    }

    fn wake(&self, server: &McpServerId, tasks: &BackgroundTasks) -> watch::Receiver<u64> {
        super::event_wake::spawn(Arc::clone(&self.pool), server.clone(), tasks)
    }
}
