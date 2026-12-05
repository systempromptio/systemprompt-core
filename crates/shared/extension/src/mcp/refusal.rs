//! [`RefusalClass`], the one vocabulary all MCP tool refusals map to.
//!
//! A refused tool result carries the member's own `code` (its precise
//! reason, such as `stale_base` or `tombstoned`) and a `class` from this set
//! under [`REFUSAL_CLASS_KEY`], so an agent acts on any member's refusal the
//! same way: `conflict` means the state moved under the call (re-read, re-aim,
//! retry), `forbidden` never succeeds as asked, `not_found` names nothing the
//! caller can see, `invalid_input` needs a different call, `limited` waits
//! or shrinks the call, and `unavailable` is switched off here.
//!
//! The helpers here are the one way a member raises and answers a refusal: a
//! handler returns [`refused`] (an `invalid_params` [`McpError`] whose `data`
//! is the refusal's structured content, [`refusal_content`] for a bare code),
//! and the dispatch boundary reads it back with [`tagged_code`] or
//! [`tagged_content`] and answers [`refusal_tool_result`], a tool result
//! with `isError: true` whose text is the error's message.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, ContentBlock};
use serde::Serialize;
use serde_json::Value;

pub const REFUSAL_CLASS_KEY: &str = "class";

/// The class of a refused tool call, shared by every member's refusal codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalClass {
    Forbidden,
    NotFound,
    InvalidInput,
    Conflict,
    Limited,
    Unavailable,
}

impl RefusalClass {
    pub const ALL: [Self; 6] = [
        Self::Forbidden,
        Self::NotFound,
        Self::InvalidInput,
        Self::Conflict,
        Self::Limited,
        Self::Unavailable,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Forbidden => "forbidden",
            Self::NotFound => "not_found",
            Self::InvalidInput => "invalid_input",
            Self::Conflict => "conflict",
            Self::Limited => "limited",
            Self::Unavailable => "unavailable",
        }
    }

    #[must_use]
    pub fn parse(class: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == class)
    }
}

// JSON: MCP structured refusal content, untyped by the protocol.
#[must_use]
pub fn refusal_content(code: &str, class: RefusalClass) -> Value {
    serde_json::json!({ "code": code, REFUSAL_CLASS_KEY: class.as_str() })
}

// JSON: the refusal content travels as the error's untyped `data`.
#[must_use]
pub fn refused(message: impl Into<String>, content: Option<Value>) -> McpError {
    McpError::invalid_params(message.into(), content)
}

#[must_use]
pub fn tagged_code(error: &McpError) -> Option<&str> {
    error
        .data
        .as_ref()
        .and_then(|data| data.get("code"))
        .and_then(Value::as_str)
}

// JSON: the refusal content travels as the error's untyped `data`.
#[must_use]
pub fn tagged_content(error: &McpError) -> Option<&Value> {
    error
        .data
        .as_ref()
        .filter(|data| data.get("code").is_some_and(Value::is_string))
}

// JSON: MCP structured refusal content, untyped by the protocol.
#[must_use]
pub fn refusal_tool_result(error: &McpError, content: Value) -> CallToolResult {
    let mut result = CallToolResult::error(vec![ContentBlock::text(error.message.to_string())]);
    result.structured_content = Some(content);
    result
}
