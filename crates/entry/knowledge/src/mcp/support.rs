//! What every knowledge tool shares: the caller and the translation of
//! failures into tool errors.
//!
//! A refusal is an `invalid_params` error whose `data` names the stable
//! `key` of [`KnowledgeFailure::key`]; a failure of the store or the model
//! is logged with its cause and answered with a fixed message.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use serde::Serialize;
use systemprompt_models::execution::context::RequestContext;

use crate::backend::{KnowledgeFailure, KnowledgeRequestCaller};

#[derive(Debug, Clone, Copy, Serialize)]
struct RefusalData {
    key: &'static str,
}

pub(super) fn caller(ctx: &RequestContext) -> Result<KnowledgeRequestCaller, McpError> {
    let user = ctx.user.as_ref().ok_or_else(|| {
        McpError::invalid_params(
            "knowledge tools act as the signed-in user; this call carried no authenticated user",
            None,
        )
    })?;
    Ok(KnowledgeRequestCaller::new(
        user.id.clone(),
        user.roles.clone(),
    ))
}

pub(super) fn tool_error(failure: KnowledgeFailure) -> McpError {
    match failure {
        KnowledgeFailure::Unavailable(_)
        | KnowledgeFailure::SearchUnavailable(_)
        | KnowledgeFailure::AnswerUnavailable(_)
        | KnowledgeFailure::Internal(_) => {
            tracing::error!(
                error = %failure,
                cause = ?std::error::Error::source(&failure),
                "knowledge tool failed"
            );
            McpError::internal_error(failure.to_string(), None)
        },
        refused => {
            let data = match serde_json::to_value(RefusalData { key: refused.key() }) {
                Ok(data) => Some(data),
                Err(error) => {
                    tracing::warn!(%error, "knowledge tool refusal data was not encoded");
                    None
                },
            };
            McpError::invalid_params(refused.to_string(), data)
        },
    }
}
