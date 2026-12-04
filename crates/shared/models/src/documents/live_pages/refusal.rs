//! The stable keys a live-page request answers with when it does not
//! succeed.
//!
//! The keys naming a tool call's or a publish's outcome are the artifact
//! runtime's own (`server_not_connected`, `not_in_manifest`,
//! `blocked_by_policy`, `approval_required`, `tool_error`,
//! `server_unavailable`, `bad_request`, `conflict`, `not_writer`,
//! `not_declared`, `too_large`, `invalid_content`); `reauth`, `not_found`
//! and `internal` are about the viewer's own request, and `needs_reauth` is a
//! connector the viewer must connect again. The same key is the `outcome` of
//! a call's audit row, beside `ok` and `cached`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::DocumentRevisionId;

/// One refusal a page's runtime switches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePageCode {
    Reauth,
    NotFound,
    BadRequest,
    ServerNotConnected,
    NeedsReauth,
    NotInManifest,
    BlockedByPolicy,
    ApprovalRequired,
    ToolError,
    ServerUnavailable,
    Conflict,
    NotWriter,
    NotDeclared,
    TooLarge,
    InvalidContent,
    Internal,
}

impl LivePageCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reauth => "reauth",
            Self::NotFound => "not_found",
            Self::BadRequest => "bad_request",
            Self::ServerNotConnected => "server_not_connected",
            Self::NeedsReauth => "needs_reauth",
            Self::NotInManifest => "not_in_manifest",
            Self::BlockedByPolicy => "blocked_by_policy",
            Self::ApprovalRequired => "approval_required",
            Self::ToolError => "tool_error",
            Self::ServerUnavailable => "server_unavailable",
            Self::Conflict => "conflict",
            Self::NotWriter => "not_writer",
            Self::NotDeclared => "not_declared",
            Self::TooLarge => "too_large",
            Self::InvalidContent => "invalid_content",
            Self::Internal => "internal",
        }
    }

    #[must_use]
    pub const fn http_status(self) -> u16 {
        match self {
            Self::Reauth => 401,
            Self::NotInManifest | Self::BlockedByPolicy | Self::NotWriter | Self::NotDeclared => {
                403
            },
            Self::ApprovalRequired => 428,
            Self::NotFound => 404,
            Self::BadRequest | Self::InvalidContent => 400,
            Self::ServerNotConnected | Self::NeedsReauth | Self::Conflict => 409,
            Self::TooLarge => 413,
            Self::ToolError => 422,
            Self::ServerUnavailable => 503,
            Self::Internal => 500,
        }
    }

    #[must_use]
    pub const fn is_denial(self) -> bool {
        matches!(
            self,
            Self::Reauth | Self::BlockedByPolicy | Self::ServerNotConnected | Self::NeedsReauth
        )
    }
}

/// The body of a refused live-page request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePageRefusalBody {
    pub error: String,
    pub error_key: LivePageCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<DocumentRevisionId>,
}
