//! Classifying the one JSON-RPC frame a remote role posts, as the strict
//! read gave it: a `tools/call` with its id, tool, arguments and the held
//! call it names, a frame the proxy passes, or one it refuses.
//!
//! A role may send only a single JSON-RPC object whose method is one of
//! [`ROLE_METHODS`]: the session's setup and liveness, the tool list, a
//! cancellation, and `tools/call` (which is governed), carrying no top-level
//! key but [`FRAME_KEYS`]. Any other method, a frame with no method or with
//! any other key (a reply to a request the server sent, such as an
//! elicitation or a sampling request, which is the owner's to answer, carries
//! `result` or `error`) and any batch are refused.
//!
//! Any other caller's frame ([`classify_any`]) is judged only when it is a
//! `tools/call`: every other frame passes, a batch carrying a `tools/call`
//! is refused (the proxy judges one call at a time), and a frame that is not a
//! JSON-RPC object is unreadable.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;
use serde_json::Value;
use systemprompt_identifiers::{CallId, McpToolName};
use systemprompt_models::sessions::HELD_CALL_META_KEY;

const TOOLS_CALL: &str = "tools/call";
const SHOWN_METHOD_LIMIT: usize = 64;

pub const FRAME_KEYS: &[&str] = &["jsonrpc", "id", "method", "params"];

pub const ROLE_METHODS: &[&str] = &[
    "initialize",
    "notifications/initialized",
    "ping",
    "tools/list",
    "notifications/cancelled",
    TOOLS_CALL,
];

/// One frame a remote role sent, as the proxy governs it.
#[derive(Debug, Clone, PartialEq)]
pub enum RoleFrame {
    Pass,
    Call {
        // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
        id: Value,
        tool: McpToolName,
        // JSON: the tool's arguments, whose schema the MCP server owns.
        arguments: Value,
        held: Option<CallId>,
    },
    InvalidName {
        // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
        id: Value,
        raw_name: Option<String>,
    },
    NotAllowed {
        // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
        id: Value,
        sent: String,
    },
    Unreadable,
}

#[derive(Deserialize)]
struct Frame {
    #[serde(default)]
    method: Option<String>,
    // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    params: Option<Params>,
}

#[derive(Deserialize)]
struct Params {
    // JSON: the tool name as sent; anything but a valid name is refused.
    #[serde(default)]
    name: Option<Value>,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    #[serde(default)]
    arguments: Option<Value>,
    // JSON: MCP request metadata; only the held call key is read.
    #[serde(default, rename = "_meta")]
    meta: Option<Value>,
}

// JSON: the request's `_meta` object, read for the held call key alone.
fn held_call(meta: Option<&Value>) -> Option<CallId> {
    meta?
        .get(HELD_CALL_META_KEY)?
        .as_str()
        .and_then(|raw| CallId::try_new(raw.to_owned()).ok())
}

#[must_use]
// JSON: the frame as the strict read gave it.
pub fn classify(frame: &Value) -> RoleFrame {
    if frame.is_array() {
        return RoleFrame::NotAllowed {
            id: Value::Null,
            sent: "a batch".to_owned(),
        };
    }
    if let Some(object) = frame.as_object()
        && let Some(key) = object
            .keys()
            .find(|key| !FRAME_KEYS.contains(&key.as_str()))
    {
        let shown: String = key.chars().take(SHOWN_METHOD_LIMIT).collect();
        return RoleFrame::NotAllowed {
            id: object.get("id").cloned().unwrap_or(Value::Null),
            sent: format!("a frame carrying {shown:?}"),
        };
    }
    let Ok(frame) = Frame::deserialize(frame) else {
        return RoleFrame::Unreadable;
    };
    let id = frame.id.unwrap_or(Value::Null);
    let Some(method) = frame.method else {
        return RoleFrame::NotAllowed {
            id,
            sent: "a frame with no method".to_owned(),
        };
    };
    if !ROLE_METHODS.contains(&method.as_str()) {
        let shown: String = method.chars().take(SHOWN_METHOD_LIMIT).collect();
        return RoleFrame::NotAllowed {
            id,
            sent: format!("method {shown:?}"),
        };
    }
    if method != TOOLS_CALL {
        return RoleFrame::Pass;
    }
    call_frame(id, frame.params)
}

#[must_use]
// JSON: a frame any caller but a remote role posts, as the strict read gave it.
pub fn classify_any(frame: &Value) -> RoleFrame {
    if let Some(frames) = frame.as_array() {
        let carries_call = frames
            .iter()
            .any(|item| item.get("method").and_then(Value::as_str) == Some(TOOLS_CALL));
        return if carries_call {
            RoleFrame::NotAllowed {
                id: Value::Null,
                sent: "a batch carrying tools/call".to_owned(),
            }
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
    call_frame(frame.id.unwrap_or(Value::Null), frame.params)
}

// JSON: the JSON-RPC `id` of a `tools/call` frame.
fn call_frame(id: Value, params: Option<Params>) -> RoleFrame {
    let params = params.unwrap_or(Params {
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
