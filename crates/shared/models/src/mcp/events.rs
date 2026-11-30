//! MCP Events (SEP-3415) as a hosted toolset declares and publishes them.
//!
//! A [`ToolsetEventType`] is one entry of `events/list`: its name, what it
//! means, the JSON Schema of a subscription's `arguments` and the JSON Schema
//! of an event's `data`. A [`ToolsetEvent`] is one published occurrence. Its
//! `id` is the wire `eventId` and never changes across replays; its `cursor`
//! is its position in the server's event log. [`EventAudience`] bounds who may
//! receive it: every permitted subscriber of the type, or one person.
//!
//! A publisher names each occurrence with a key of its own. Publishing the
//! same key again for the same type yields the event already stored, so a
//! source that retries does not produce a second event. An event's `data` is
//! at most [`MAX_EVENT_DATA_BYTES`] when serialised.
//!
//! An event type is visible to the callers its toolset's access admits, so a
//! type needs no access block of its own.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use systemprompt_identifiers::{McpEventId, UserId};

use crate::auth::AuthenticatedUser;

pub const EVENTS_EXTENSION_ID: &str = "io.modelcontextprotocol/events";
pub const EVENT_HEADER_ANNOTATION: &str = "x-mcp-header";
pub const MAX_EVENT_DATA_BYTES: usize = 64 * 1024;

/// One event type a toolset declares.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolsetEventType {
    pub name: String,
    pub description: String,
    pub input_schema: Map<String, Value>, // JSON: toolset-owned schema of the arguments
    pub payload_schema: Map<String, Value>, // JSON: toolset-owned JSON Schema of an event's data
}

impl ToolsetEventType {
    #[must_use]
    pub fn annotates_headers(&self) -> bool {
        self.input_schema
            .get("properties")
            .and_then(Value::as_object)
            .is_some_and(|properties| {
                properties.values().any(|property| {
                    property
                        .as_object()
                        .is_some_and(|property| property.contains_key(EVENT_HEADER_ANNOTATION))
                })
            })
    }
}

/// Who may receive one published event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventAudience {
    Everyone,
    User(UserId),
}

impl EventAudience {
    #[must_use]
    pub const fn user(&self) -> Option<&UserId> {
        match self {
            Self::Everyone => None,
            Self::User(user) => Some(user),
        }
    }

    #[must_use]
    pub fn admits(&self, user: Option<&UserId>) -> bool {
        match self {
            Self::Everyone => true,
            Self::User(owner) => user == Some(owner),
        }
    }
}

/// One published event, as stored and as replayed.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolsetEvent {
    pub id: McpEventId,
    pub cursor: i64,
    pub name: String,
    pub audience: EventAudience,
    pub occurred_at: DateTime<Utc>,
    pub data: Map<String, Value>, // JSON: toolset-owned payload matching the type's payload schema
}

/// One caller's subscription to one event type.
#[derive(Debug, Clone, Copy)]
pub struct EventSubscription<'a> {
    pub name: &'a str,
    pub arguments: &'a Map<String, Value>, // JSON: caller-supplied subscription arguments
    pub user: Option<&'a AuthenticatedUser>,
}
