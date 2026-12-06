//! Issue tool refusals.
//!
//! A refusal is an [`McpError`] whose `data` carries a `code` and its shared
//! [`RefusalClass`], turned into an
//! `isError` tool result at the dispatch boundary; [`tool_error`] maps
//! [`IssuesError`] onto those codes. Infrastructure failures are
//! logged with their cause and answered with a fixed message.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use rmcp::model::CallToolResult;
use serde::Serialize;
use systemprompt_extension::mcp::{
    RefusalClass, refusal_content, refusal_tool_result, refused, tagged_content,
};
use systemprompt_files::issues::IssuesError;
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::execution::context::RequestContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueRefusalCode {
    Forbidden,
    Disabled,
    InvalidParams,
    RateLimited,
    NotFound,
    NotActive,
    AttachmentsFull,
    UploadNotReady,
    UploadsUnavailable,
}

impl IssueRefusalCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Forbidden => "forbidden",
            Self::Disabled => "disabled",
            Self::InvalidParams => "invalid_params",
            Self::RateLimited => "rate_limited",
            Self::NotFound => "not_found",
            Self::NotActive => "not_active",
            Self::AttachmentsFull => "attachments_full",
            Self::UploadNotReady => "upload_not_ready",
            Self::UploadsUnavailable => "uploads_unavailable",
        }
    }

    #[must_use]
    pub const fn class(self) -> RefusalClass {
        match self {
            Self::Forbidden => RefusalClass::Forbidden,
            Self::Disabled | Self::UploadsUnavailable => RefusalClass::Unavailable,
            Self::InvalidParams => RefusalClass::InvalidInput,
            Self::RateLimited | Self::AttachmentsFull => RefusalClass::Limited,
            Self::NotFound => RefusalClass::NotFound,
            Self::NotActive | Self::UploadNotReady => RefusalClass::Conflict,
        }
    }
}

#[must_use]
pub fn refusal(code: IssueRefusalCode, message: impl Into<String>) -> McpError {
    refused(message, Some(refusal_content(code.as_str(), code.class())))
}

#[must_use]
pub fn refusal_result(error: &McpError) -> Option<CallToolResult> {
    let content = tagged_content(error)?;
    Some(refusal_tool_result(error, content.clone()))
}

#[must_use]
#[expect(
    clippy::needless_pass_by_value,
    reason = "handlers pass it as the fn pointer of map_err over an owned IssuesError"
)]
pub fn tool_error(error: IssuesError) -> McpError {
    let code = match &error {
        IssuesError::Disabled => IssueRefusalCode::Disabled,
        IssuesError::Invalid { .. } => IssueRefusalCode::InvalidParams,
        IssuesError::RateLimited { .. } => IssueRefusalCode::RateLimited,
        IssuesError::TriageForbidden => IssueRefusalCode::Forbidden,
        IssuesError::NotFound(_) => IssueRefusalCode::NotFound,
        IssuesError::NotActive(_) => IssueRefusalCode::NotActive,
        IssuesError::AttachmentsFull { .. } => IssueRefusalCode::AttachmentsFull,
        IssuesError::UploadNotReady(_) => IssueRefusalCode::UploadNotReady,
        IssuesError::Repository(_)
        | IssuesError::Database(_)
        | IssuesError::Notifications(_)
        | IssuesError::NotificationKind(_) => {
            tracing::error!(
                error = %error,
                cause = ?std::error::Error::source(&error),
                "issue tool failed"
            );
            return McpError::internal_error("the issue store failed; try the call again", None);
        },
    };
    refusal(code, error.to_string())
}

pub fn caller(ctx: &RequestContext) -> Result<&AuthenticatedUser, McpError> {
    ctx.user.as_ref().ok_or_else(|| {
        refusal(
            IssueRefusalCode::Forbidden,
            "issue tools act as the signed-in user; this call carried no authenticated user",
        )
    })
}
