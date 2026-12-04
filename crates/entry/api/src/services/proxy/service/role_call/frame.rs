//! Classifying the one JSON-RPC frame a remote role posts, as the strict
//! read gave it: a `tools/call` with its id, tool, arguments and the held
//! call it names, or a frame the proxy passes or cannot govern.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;
use serde_json::Value;
use systemprompt_identifiers::{CallId, McpToolName};
use systemprompt_models::sessions::HELD_CALL_META_KEY;

const TOOLS_CALL: &str = "tools/call";

/// One frame a remote role sent, as the proxy governs it.
#[derive(Debug, Clone, PartialEq)]
pub enum RoleFrame {
    Pass,
    Call {
        // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
        id: serde_json::Value,
        tool: McpToolName,
        // JSON: the tool's arguments, whose schema the MCP server owns.
        arguments: serde_json::Value,
        held: Option<CallId>,
    },
    InvalidName {
        // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
        id: serde_json::Value,
        raw_name: Option<String>,
    },
    Unreadable,
}

#[derive(Deserialize)]
struct Frame {
    #[serde(default)]
    method: Option<String>,
    // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
    #[serde(default)]
    id: Option<serde_json::Value>,
    #[serde(default)]
    params: Option<Params>,
}

#[derive(Deserialize)]
struct Params {
    // JSON: the tool name as sent; anything but a valid name is refused.
    #[serde(default)]
    name: Option<serde_json::Value>,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    #[serde(default)]
    arguments: Option<serde_json::Value>,
    // JSON: MCP request metadata; only the held call key is read.
    #[serde(default, rename = "_meta")]
    meta: Option<serde_json::Value>,
}

// JSON: the request's `_meta` object, read for the held call key alone.
fn held_call(meta: Option<&serde_json::Value>) -> Option<CallId> {
    meta?
        .get(HELD_CALL_META_KEY)?
        .as_str()
        .and_then(|raw| CallId::try_new(raw.to_owned()).ok())
}

#[must_use]
// JSON: the frame as the strict read gave it.
pub fn classify(frame: &Value) -> RoleFrame {
    if let Some(batch) = frame.as_array() {
        let calls = batch
            .iter()
            .any(|frame| frame.get("method").and_then(Value::as_str) == Some(TOOLS_CALL));
        return if calls {
            RoleFrame::Unreadable
        } else {
            RoleFrame::Pass
        };
    }
    let Ok(frame) = Frame::deserialize(frame) else {
        return RoleFrame::Unreadable;
    };
    if frame.method.as_deref() != Some(TOOLS_CALL) {
        return RoleFrame::Pass;
    }
    let id = frame.id.unwrap_or(Value::Null);
    let params = frame.params.unwrap_or(Params {
        name: None,
        arguments: None,
        meta: None,
    });
    let held = held_call(params.meta.as_ref());
    match params.name {
        Some(Value::String(raw)) => match McpToolName::try_new(raw.as_str()) {
            Ok(tool) => RoleFrame::Call {
                id,
                tool,
                arguments: params.arguments.unwrap_or_else(|| serde_json::json!({})),
                held,
            },
            Err(_) => RoleFrame::InvalidName {
                id,
                raw_name: Some(raw),
            },
        },
        Some(other) => RoleFrame::InvalidName {
            id,
            raw_name: Some(other.to_string()),
        },
        None => RoleFrame::InvalidName { id, raw_name: None },
    }
}
