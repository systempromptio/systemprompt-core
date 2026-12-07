//! The state of the MCP connections a session's agent reaches, as a
//! `Remote` role reports them and the instance serves them to the owner.
//!
//! The role writes the whole set as one
//! [`RemoteRoleLine::Status`](super::RemoteRoleLine::Status) at start and
//! whenever a connection changes. The instance keeps the latest in the
//! session's own log, as a custom event named [`CONNECTIONS_EVENT`]: the name
//! is reserved, so a role's `Event` line can never write it, and no table
//! holds it beside the log. The owner reads it back as [`SessionConnections`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};

pub const CONNECTIONS_EVENT: &str = "session_connections";

/// The most connections the instance keeps from one reported status.
pub const MAX_CONNECTIONS: usize = 256;

/// The most bytes of one connection's error the instance keeps.
pub const MAX_CONNECTION_ERROR_BYTES: usize = 512;

/// Where one MCP connection stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Connecting,
    Connected,
    Failed,
    Disabled,
    NeedsAuth,
}

/// One MCP server the agent reaches: its state, the tools it lists once
/// connected, and the error it failed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub server: String,
    pub state: ConnectionState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Every connection of one session as last reported, the value of its
/// [`CONNECTIONS_EVENT`] and the body of the session's connections route.
/// None reported reads as an empty list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionConnections {
    pub connections: Vec<ConnectionStatus>,
}

impl SessionConnections {
    /// The status as the instance keeps it: at most [`MAX_CONNECTIONS`]
    /// connections, each error cut to [`MAX_CONNECTION_ERROR_BYTES`] at a
    /// character boundary.
    #[must_use]
    pub fn capped(mut self) -> Self {
        self.connections.truncate(MAX_CONNECTIONS);
        for connection in &mut self.connections {
            if let Some(error) = connection.error.as_mut()
                && error.len() > MAX_CONNECTION_ERROR_BYTES
            {
                let mut end = MAX_CONNECTION_ERROR_BYTES;
                while !error.is_char_boundary(end) {
                    end -= 1;
                }
                error.truncate(end);
            }
        }
        self
    }

    #[must_use]
    pub fn event(&self) -> Option<AgUiEvent> {
        let value = serde_json::to_value(self).ok()?;
        Some(AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
                name: CONNECTIONS_EVENT.to_owned(),
                value,
            })),
        })
    }

    #[must_use]
    pub fn of_event(event: &AgUiEvent) -> Option<Self> {
        let AgUiEvent::Custom { payload, .. } = event else {
            return None;
        };
        let CustomPayload::Generic(generic) = payload.as_ref() else {
            return None;
        };
        if generic.name != CONNECTIONS_EVENT {
            return None;
        }
        serde_json::from_value(generic.value.clone()).ok()
    }
}
