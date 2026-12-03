//! The `demo-events` toolset: one event type, `tick`, published once a
//! minute.
//!
//! It serves no tools. A deployment hosts it with
//! `toolsets: [{id: demo-events}]` to exercise MCP Events end to end —
//! `events/list`, `events/stream`, the cursor and replay after a reconnect —
//! before any business event exists. The subscription argument `every`
//! (minutes, default 1) keeps only the ticks whose minute it divides. A tick
//! is keyed by its minute, so two processes hosting the toolset publish one.
//! It publishes through the event store the `mcp` member provides, and is
//! unavailable in a composition without one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use async_trait::async_trait;
use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, Tool};
use serde_json::{Map, Value, json};
use systemprompt_extension::mcp::{DynMcpEventStore, McpEventPublisher, McpToolset, ToolsetCall};
use systemprompt_identifiers::{McpEventKey, McpServerId};
use systemprompt_models::mcp::{EventAudience, EventSubscription, ToolsetEvent, ToolsetEventType};

use super::factory::ToolsetBuildResult;
use crate::HostContext;

pub const DEMO_EVENTS_TOOLSET: &str = "demo-events";
pub const TICK_EVENT: &str = "tick";

const TICK_INTERVAL: Duration = Duration::from_secs(60);
const EVERY_ARGUMENT: &str = "every";
const MINUTE_FIELD: &str = "minute";
const MAX_EVERY: u64 = 1440;

#[derive(Debug)]
struct DemoEventsToolset;

// JSON: a JSON Schema or event payload written inline with `json!`
fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(object) => object,
        _ => Map::new(),
    }
}

// JSON: caller-supplied subscription arguments
fn every(arguments: &Map<String, Value>) -> Option<u64> {
    match arguments.get(EVERY_ARGUMENT) {
        None | Some(Value::Null) => Some(1),
        Some(value) => value
            .as_u64()
            .filter(|every| (1..=MAX_EVERY).contains(every)),
    }
}

#[async_trait]
impl McpToolset for DemoEventsToolset {
    fn id(&self) -> &str {
        DEMO_EVENTS_TOOLSET
    }

    fn tools(&self) -> Vec<Tool> {
        Vec::new()
    }

    async fn call(&self, call: ToolsetCall<'_>) -> Result<CallToolResult, McpError> {
        Err(McpError::invalid_params(
            format!("Unknown tool: '{}'", call.request.name),
            None,
        ))
    }

    fn event_types(&self) -> Vec<ToolsetEventType> {
        vec![ToolsetEventType {
            name: TICK_EVENT.to_owned(),
            description: "Fires once a minute. A demonstration event with no business meaning."
                .to_owned(),
            input_schema: object(json!({
                "type": "object",
                "properties": {
                    EVERY_ARGUMENT: {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": MAX_EVERY,
                        "default": 1,
                        "description": "Deliver only the ticks whose minute this divides.",
                    },
                },
                "additionalProperties": false,
            })),
            payload_schema: object(json!({
                "type": "object",
                "properties": {
                    MINUTE_FIELD: {
                        "type": "integer",
                        "description": "Minutes since the Unix epoch at the tick.",
                    },
                },
                "required": [MINUTE_FIELD],
            })),
        }]
    }

    fn validate_subscription(&self, subscription: &EventSubscription<'_>) -> Result<(), McpError> {
        if every(subscription.arguments).is_some() {
            return Ok(());
        }
        Err(McpError::invalid_params(
            format!("'{EVERY_ARGUMENT}' must be an integer from 1 to {MAX_EVERY}"),
            None,
        ))
    }

    fn accepts(&self, subscription: &EventSubscription<'_>, event: &ToolsetEvent) -> bool {
        let Some(every) = every(subscription.arguments) else {
            return false;
        };
        event
            .data
            .get(MINUTE_FIELD)
            .and_then(Value::as_u64)
            .is_some_and(|minute| minute % every == 0)
    }
}

async fn tick(publisher: &McpEventPublisher) {
    let minute = chrono::Utc::now().timestamp().div_euclid(60);
    let data = object(json!({ MINUTE_FIELD: minute }));
    let key = McpEventKey::new(minute.to_string());
    if let Err(error) = publisher
        .publish(TICK_EVENT, &key, &EventAudience::Everyone, data)
        .await
    {
        tracing::warn!(error = %error, "demo tick was not published");
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is the ToolsetBuildFn pointer"
)]
pub(super) fn build_demo_events(host: &HostContext, server: &McpServerId) -> ToolsetBuildResult {
    let Some(store) = host.state().find::<DynMcpEventStore>() else {
        return Ok(None);
    };
    let publisher = McpEventPublisher::new(std::sync::Arc::clone(store), server.clone());
    host.background_tasks()
        .spawn_cancellable("mcp_demo_events_tick", move |shutdown| async move {
            let mut ticker = tokio::time::interval(TICK_INTERVAL);
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => return,
                    _ = ticker.tick() => tick(&publisher).await,
                }
            }
        });
    Ok(Some(Box::new(DemoEventsToolset)))
}
