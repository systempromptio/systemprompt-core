//! Refusals over MCP: a tool-level failure an agent can act on.
//!
//! A refusal is a tool result with `isError: true`, never a JSON-RPC error.
//! Its `structuredContent` is the `Refusal`; the retry prose stays in
//! `content[0].text`. Handlers raise a refusal as an [`McpError`] whose
//! `data` is the serialised `Refusal` with its code's shared `class`;
//! [`refusal_result`] turns it back into the tool result at the dispatch
//! boundary.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use rmcp::model::{CallToolResult, ErrorCode};
use systemprompt_extension::mcp::{
    REFUSAL_CLASS_KEY, refusal_tool_result, tagged_code, tagged_content,
};

use crate::refusal::{Refusal, RefusalCode, Refused};

// JSON: MCP structured refusal content, untyped by the protocol.
fn structured(refusal: &Refusal) -> Result<serde_json::Value, serde_json::Error> {
    let mut value = serde_json::to_value(refusal)?;
    if let Some(fields) = value.as_object_mut() {
        fields.insert(
            REFUSAL_CLASS_KEY.to_owned(),
            refusal.code.class().as_str().into(),
        );
    }
    Ok(value)
}

#[must_use]
pub fn refused_error(refused: Refused) -> McpError {
    let Refused { refusal, message } = refused;
    let data = match structured(&refusal) {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(error = %error, code = refusal.code.as_str(), "refusal detail was not serialised");
            None
        },
    };
    systemprompt_extension::mcp::refused(message, data)
}

#[must_use]
pub fn refusal(code: RefusalCode, message: impl Into<String>) -> McpError {
    refused_error(Refusal::new(code).with_message(message))
}

#[must_use]
pub fn refusal_code(error: &McpError) -> Option<RefusalCode> {
    tagged_code(error)
        .and_then(RefusalCode::parse)
        .or_else(|| (error.code == ErrorCode::INVALID_PARAMS).then_some(RefusalCode::InvalidParams))
}

#[must_use]
pub fn refusal_result(error: &McpError) -> Option<CallToolResult> {
    let structured = match tagged_content(error) {
        Some(data) => data.clone(),
        None if error.code == ErrorCode::INVALID_PARAMS => {
            structured(&Refusal::new(RefusalCode::InvalidParams)).ok()?
        },
        None => return None,
    };
    Some(refusal_tool_result(error, structured))
}
