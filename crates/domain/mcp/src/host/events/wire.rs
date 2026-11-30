//! The SEP-3415 wire shapes the host emits: the `events/list` result, the
//! stream notifications, the closing result and the extension's error codes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::SecondsFormat;
use rmcp::ErrorData as McpError;
use rmcp::model::{
    CustomNotification, CustomResult, ErrorCode, NotificationMetaObject, RequestId,
    ServerNotification,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use systemprompt_models::mcp::{ToolsetEvent, ToolsetEventType};

pub(super) const LIST_METHOD: &str = "events/list";
pub(super) const STREAM_METHOD: &str = "events/stream";

const ACTIVE: &str = "notifications/events/active";
const EVENT: &str = "notifications/events/event";
const HEARTBEAT: &str = "notifications/events/heartbeat";
const ERROR: &str = "notifications/events/error";
const TERMINATED: &str = "notifications/events/terminated";
const SUBSCRIPTION_ID_KEY: &str = "io.modelcontextprotocol/subscriptionId";

const NOT_FOUND: ErrorCode = ErrorCode(-32023);
const FORBIDDEN: ErrorCode = ErrorCode(-32024);
const RESOURCE_EXHAUSTED: ErrorCode = ErrorCode(-32025);
const UNSUPPORTED: ErrorCode = ErrorCode(-32026);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StreamParams {
    pub name: String,
    #[serde(default)]
    pub arguments: Map<String, Value>, // JSON: caller-supplied subscription arguments
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub max_age_ms: Option<u64>,
    #[serde(default)]
    pub heartbeat_ms: Option<u64>,
}

pub(super) fn list_result(types: &[&ToolsetEventType]) -> CustomResult {
    let events: Vec<Value> = types
        .iter()
        .map(|event| {
            json!({
                "name": event.name,
                "description": event.description,
                "delivery": ["push"],
                "inputSchema": event.input_schema,
                "payloadSchema": event.payload_schema,
            })
        })
        .collect();
    CustomResult::new(json!({ "resultType": "complete", "events": events }))
}

pub(super) fn closed(subscription: &RequestId) -> CustomResult {
    CustomResult::new(json!({
        "resultType": "complete",
        "_meta": { SUBSCRIPTION_ID_KEY: subscription },
    }))
}

// JSON: the notification's SEP-3415 params object
fn notification(method: &str, params: Value, subscription: &RequestId) -> ServerNotification {
    let mut meta = NotificationMetaObject::new();
    meta.set_subscription_id(subscription.clone());
    let mut notification = CustomNotification::new(method, Some(params));
    notification.extensions.insert(meta);
    ServerNotification::CustomNotification(notification)
}

pub(super) fn active(
    cursor: i64,
    truncated: bool,
    heartbeat_ms: u64,
    subscription: &RequestId,
) -> ServerNotification {
    notification(
        ACTIVE,
        json!({
            "cursor": cursor.to_string(),
            "truncated": truncated,
            "heartbeatMs": heartbeat_ms,
        }),
        subscription,
    )
}

pub(super) fn event(event: &ToolsetEvent, subscription: &RequestId) -> ServerNotification {
    notification(
        EVENT,
        json!({
            "eventId": event.id.as_str(),
            "name": event.name,
            "timestamp": event.occurred_at.to_rfc3339_opts(SecondsFormat::Millis, true),
            "data": event.data,
            "cursor": event.cursor.to_string(),
        }),
        subscription,
    )
}

pub(super) fn heartbeat(cursor: i64, subscription: &RequestId) -> ServerNotification {
    notification(
        HEARTBEAT,
        json!({ "cursor": cursor.to_string() }),
        subscription,
    )
}

pub(super) fn transient_error(subscription: &RequestId) -> ServerNotification {
    notification(
        ERROR,
        json!({
            "error": {
                "code": ErrorCode::INTERNAL_ERROR.0,
                "message": "UpstreamError",
                "data": { "reason": "the event log could not be read; the stream retries" },
            },
        }),
        subscription,
    )
}

pub(super) fn terminated_forbidden(subscription: &RequestId) -> ServerNotification {
    notification(
        TERMINATED,
        json!({
            "error": {
                "code": FORBIDDEN.0,
                "message": "Forbidden",
                "data": { "reason": "Access revoked" },
            },
        }),
        subscription,
    )
}

pub(super) fn terminated_unauthenticated(subscription: &RequestId) -> ServerNotification {
    notification(
        TERMINATED,
        json!({
            "error": {
                "code": FORBIDDEN.0,
                "message": "Forbidden",
                "data": { "reason": "Credential no longer valid" },
            },
        }),
        subscription,
    )
}

pub(super) fn method_not_found(method: &str) -> McpError {
    McpError::new(ErrorCode::METHOD_NOT_FOUND, method.to_owned(), None)
}

pub(super) fn not_found(name: &str) -> McpError {
    McpError::new(
        NOT_FOUND,
        format!("NotFound: unknown event '{name}'"),
        Some(json!({ "kind": "event" })),
    )
}

pub(super) fn forbidden(name: &str) -> McpError {
    McpError::new(
        FORBIDDEN,
        format!("Forbidden: event '{name}' is not granted to this caller"),
        Some(json!({ "reason": "forbidden", "event": name })),
    )
}

pub(super) fn credential_invalid() -> McpError {
    McpError::new(
        FORBIDDEN,
        "Forbidden: credential no longer valid",
        Some(json!({ "reason": "Credential no longer valid" })),
    )
}

pub(super) fn push_unsupported() -> McpError {
    McpError::new(
        UNSUPPORTED,
        "Unsupported: this server does not deliver events by push",
        Some(json!({ "feature": "deliveryMode", "value": "push" })),
    )
}

pub(super) fn subscriptions_exhausted(max: usize) -> McpError {
    McpError::new(
        RESOURCE_EXHAUSTED,
        "ResourceExhausted: too many open event streams for this caller",
        Some(json!({ "limit": "subscriptions", "max": max })),
    )
}

pub(super) fn header_mismatch(name: &str) -> McpError {
    McpError::new(
        ErrorCode::HEADER_MISMATCH,
        format!("HeaderMismatch: Mcp-Name does not name event '{name}'"),
        None,
    )
}
