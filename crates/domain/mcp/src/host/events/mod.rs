//! MCP Events (SEP-3415) for hosted toolsets: push delivery over
//! `events/stream`.
//!
//! A toolset declares event types and publishes through
//! [`McpEventPublisher`], from any process that shares the database, naming
//! each event with a key so that a repeated publish is the same event. The host
//! answers `events/list` with the types the caller's access admits and holds
//! `events/stream` open, replaying from the caller's cursor and then
//! delivering new events as they are published.
//!
//! [`McpEventHub`] is what one hosted server needs to do that: the event log,
//! the wake signal a `LISTEN` on the publish channel feeds, the stream limits
//! and the count of streams each person holds open. A service account is
//! counted against its own, separate cap. A server built without a
//! hub declares no events capability and refuses `events/stream` as
//! unsupported.
//!
//! A stream authorises its caller when it opens and again on every heartbeat,
//! against the services configuration and group membership current then. It
//! is closed cleanly at the configured maximum lifetime, so the credential a
//! subscriber presents is never older than that.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod catalogue;
mod handler;
mod stream;
mod wake;
mod wire;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Map, Value};
use sqlx::PgPool;
use systemprompt_identifiers::{McpEventKey, McpServerId};
use systemprompt_models::mcp::{EventAudience, ToolsetEvent};
use systemprompt_traits::BackgroundTasks;
use tokio::sync::watch;

pub use catalogue::{HostedEventType, HostedEvents};

use crate::error::McpDomainResult;
use crate::repository::{McpEventRepository, NewEvent};

const MIN_HEARTBEAT: Duration = Duration::from_secs(5);

/// The limits one hosted server applies to its event streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpEventsConfig {
    pub heartbeat: Duration,
    pub max_stream_lifetime: Duration,
    pub max_streams_per_user: usize,
    pub max_streams_per_service_account: usize,
}

impl McpEventsConfig {
    pub(super) fn grant_heartbeat(&self, suggested_ms: Option<u64>) -> Duration {
        suggested_ms.map_or(self.heartbeat, |ms| {
            Duration::from_millis(ms).clamp(MIN_HEARTBEAT.min(self.heartbeat), self.heartbeat)
        })
    }
}

/// Publishes one server's events into the log its streams read.
#[derive(Debug, Clone)]
pub struct McpEventPublisher {
    repository: McpEventRepository,
    server: McpServerId,
}

impl McpEventPublisher {
    pub const fn new(repository: McpEventRepository, server: McpServerId) -> Self {
        Self { repository, server }
    }

    pub async fn publish(
        &self,
        name: &str,
        key: &McpEventKey,
        audience: &EventAudience,
        // JSON: toolset-owned payload matching the type's payload schema
        data: Map<String, Value>,
    ) -> McpDomainResult<ToolsetEvent> {
        self.repository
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

/// What one hosted server serves event streams from.
#[derive(Debug, Clone)]
pub struct McpEventHub {
    pub(super) repository: McpEventRepository,
    pub(super) config: McpEventsConfig,
    pub(super) wake: watch::Receiver<u64>,
    open: Arc<Mutex<HashMap<String, usize>>>,
}

impl McpEventHub {
    pub fn start(
        repository: McpEventRepository,
        listener: Arc<PgPool>,
        server: &McpServerId,
        config: McpEventsConfig,
        tasks: &BackgroundTasks,
    ) -> Self {
        Self {
            repository,
            config,
            wake: wake::spawn(listener, server.clone(), tasks),
            open: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub(super) fn acquire(&self, holder: &str, service_account: bool) -> Result<StreamSlot, usize> {
        let cap = if service_account {
            self.config.max_streams_per_service_account
        } else {
            self.config.max_streams_per_user
        };
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let held = open.entry(holder.to_owned()).or_insert(0);
        if *held >= cap {
            return Err(cap);
        }
        *held += 1;
        drop(open);
        Ok(StreamSlot {
            open: Arc::clone(&self.open),
            holder: holder.to_owned(),
        })
    }
}

#[derive(Debug)]
pub(super) struct StreamSlot {
    open: Arc<Mutex<HashMap<String, usize>>>,
    holder: String,
}

impl Drop for StreamSlot {
    fn drop(&mut self) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(held) = open.get_mut(&self.holder) {
            *held = held.saturating_sub(1);
            if *held == 0 {
                open.remove(&self.holder);
            }
        }
    }
}
