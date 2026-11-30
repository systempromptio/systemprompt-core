//! The typed failures a gateway dispatch can end in.
//!
//! [`GatewayError`] is the one error a dispatch returns: every failure the
//! pipeline knows how to answer is a variant, and anything else is
//! [`GatewayError::Internal`], which keeps its cause for the log and answers
//! with a fixed message. The HTTP layer classifies by `match`, so a new failure
//! cannot silently fall through to a generic answer carrying its own text.
//!
//! [`DispatchError`] separates a failure that happened before the audit row
//! was opened from one already recorded against it, so the route handler
//! knows whether it still owes an audit write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::StatusCode;
use systemprompt_ai::UpstreamTargetError;
use systemprompt_traits::BoxedSource;

use crate::image_fetch::ImageFetchFailed;
use crate::policies::PolicyUnavailable;
use crate::pricing::MissingPricing;
use crate::protocol::inbound::error_type_for_status;
use crate::protocol::outbound::{OutboundError, UpstreamError};
use crate::service::upstream_refusal::UpstreamCredentialRefused;

#[derive(Debug, thiserror::Error)]
pub enum DispatchError {
    #[error(transparent)]
    PreAudit(GatewayError),
    #[error(transparent)]
    Recorded(GatewayError),
}

impl DispatchError {
    pub fn pre_audit(error: impl Into<GatewayError>) -> Self {
        Self::PreAudit(error.into())
    }

    pub fn recorded(error: impl Into<GatewayError>) -> Self {
        Self::Recorded(error.into())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GatewayError {
    #[error(transparent)]
    PolicyDenied(#[from] PolicyDenied),
    #[error(transparent)]
    PolicyUnavailable(#[from] PolicyUnavailable),
    #[error(transparent)]
    Quota(#[from] QuotaExceeded),
    #[error(transparent)]
    GuardForbidden(#[from] GuardForbidden),
    #[error(transparent)]
    GuardUnavailable(#[from] GuardUnavailable),
    #[error(transparent)]
    Governance(#[from] GovernanceDenied),
    #[error(transparent)]
    PromptRepair(#[from] PromptRepairRequired),
    #[error(transparent)]
    Safety(#[from] SafetyBlocked),
    #[error(transparent)]
    ContextWindow(#[from] ContextWindowExceeded),
    #[error(transparent)]
    ImageFetch(#[from] ImageFetchFailed),
    #[error(transparent)]
    Upstream(#[from] UpstreamError),
    #[error(transparent)]
    UpstreamCredentialRefused(#[from] UpstreamCredentialRefused),
    #[error(transparent)]
    MissingPricing(#[from] MissingPricing),
    #[error(transparent)]
    UpstreamTarget(#[from] UpstreamTargetError),
    #[error("model '{model}' has no deployment on an enabled provider")]
    NoRoute { model: String },
    #[error("gateway has no outbound adapter for wire protocol '{wire}'")]
    NoAdapter { wire: String },
    #[error(
        "personal key required for credential {credential} — add it in the bridge Settings or \
         your profile"
    )]
    PersonalKeyRequired { credential: String },
    #[error(
        "credential {credential} is served with the upstream credential your client presents: \
         send it in `Authorization` and your systemprompt credential in \
         `x-systemprompt-authorization`"
    )]
    CallerCredentialRequired { credential: String },
    #[error(
        "model '{model}' is served with the credential your client presents and reaches the \
         upstream as the request it built: call it on the {wire} API, not as {inbound}"
    )]
    CallerFormatMismatch {
        model: String,
        inbound: &'static str,
        wire: String,
    },
    #[error("gateway dispatch has no authenticated session")]
    MissingSession,
    #[error("gateway is at its limit of {limit} in-flight requests; retry shortly")]
    Saturated { limit: u32 },
    #[error("gateway {context}")]
    Internal {
        context: &'static str,
        #[source]
        source: BoxedSource,
    },
}

impl GatewayError {
    pub fn internal(context: &'static str, source: impl Into<BoxedSource>) -> Self {
        Self::Internal {
            context,
            source: source.into(),
        }
    }

    #[must_use]
    pub fn status(&self) -> StatusCode {
        match self {
            Self::PolicyDenied(_)
            | Self::Governance(_)
            | Self::PromptRepair(_)
            | Self::Safety(_)
            | Self::ContextWindow(_)
            | Self::CallerFormatMismatch { .. } => StatusCode::BAD_REQUEST,
            Self::PolicyUnavailable(_) | Self::GuardUnavailable(_) => {
                StatusCode::SERVICE_UNAVAILABLE
            },
            Self::Quota(_) | Self::Saturated { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::GuardForbidden(_) | Self::PersonalKeyRequired { .. } => StatusCode::FORBIDDEN,
            Self::CallerCredentialRequired { .. } => StatusCode::UNAUTHORIZED,
            Self::ImageFetch(image) if image.caller_fault() => StatusCode::BAD_REQUEST,
            Self::Upstream(upstream) => upstream_status(upstream),
            Self::MissingPricing(_) | Self::NoRoute { .. } | Self::NoAdapter { .. } => {
                StatusCode::NOT_FOUND
            },
            Self::UpstreamTarget(target) if is_unservable_target(target) => StatusCode::NOT_FOUND,
            Self::ImageFetch(_)
            | Self::UpstreamCredentialRefused(_)
            | Self::UpstreamTarget(_)
            | Self::MissingSession
            | Self::Internal { .. } => StatusCode::BAD_GATEWAY,
        }
    }

    #[must_use]
    pub fn error_type(&self) -> &'static str {
        error_type_for_status(self.status())
    }

    #[must_use]
    pub const fn upstream(&self) -> Option<&UpstreamError> {
        match self {
            Self::Upstream(upstream) => Some(upstream),
            Self::UpstreamCredentialRefused(refused) => Some(&*refused.source),
            _ => None,
        }
    }
}

impl From<OutboundError> for GatewayError {
    fn from(error: OutboundError) -> Self {
        match error {
            OutboundError::Upstream(upstream) => Self::Upstream(upstream),
            other @ (OutboundError::RenderBody { .. }
            | OutboundError::ReadBody { .. }
            | OutboundError::DecodeBody { .. }) => Self::internal("outbound request failed", other),
        }
    }
}

#[must_use]
pub fn upstream_status(error: &UpstreamError) -> StatusCode {
    match error {
        UpstreamError::Status { status, .. } => match *status {
            400 | 404 | 422 => StatusCode::from_u16(*status).unwrap_or(StatusCode::BAD_REQUEST),
            429 => StatusCode::TOO_MANY_REQUESTS,
            408 | 504 => StatusCode::GATEWAY_TIMEOUT,
            _ => StatusCode::BAD_GATEWAY,
        },
        UpstreamError::Relayed { status, .. } => match *status {
            401 | 403 => StatusCode::BAD_GATEWAY,
            _ => StatusCode::from_u16(*status).unwrap_or(StatusCode::BAD_GATEWAY),
        },
        UpstreamError::Transport { .. } | UpstreamError::UnreadableBody { .. } => {
            StatusCode::BAD_GATEWAY
        },
        UpstreamError::Timeout { .. } => StatusCode::GATEWAY_TIMEOUT,
    }
}

// Why: a missing credential or price is a deployment that cannot serve this
// model, not an outage. Any 5xx makes the Anthropic and OpenAI SDKs retry a
// request that can never succeed; 404 is what both providers answer for a
// model they do not serve, so clients surface it once instead of looping.
const fn is_unservable_target(error: &UpstreamTargetError) -> bool {
    matches!(
        error,
        UpstreamTargetError::MissingSecret { .. }
            | UpstreamTargetError::ApiKeyOnVertex { .. }
            | UpstreamTargetError::MalformedCredential { .. }
            | UpstreamTargetError::Endpoint { .. }
    )
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct PolicyDenied(pub String);

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct QuotaExceeded {
    pub message: String,
    pub retry_after_seconds: i32,
    pub detail: Option<crate::quota::QuotaDetail>,
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct GuardForbidden {
    pub message: String,
}

/// A denial from the typed four-stage governance chain — the same engine and
/// the same operator-configured policies that govern MCP tool calls.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct GovernanceDenied {
    pub policy: String,
    pub message: String,
}

/// A secret-scan denial the gateway could not repair; `locations` names the
/// provider-payload fields the client must fix before retrying.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct PromptRepairRequired {
    pub message: String,
    pub locations: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct SafetyBlocked {
    pub category: String,
    pub message: String,
}

/// A request whose estimated input does not fit the selected deployment's
/// context window, with no `context_fallbacks` deployment it fits; refused
/// before any upstream call.
#[derive(Debug, thiserror::Error)]
#[error(
    "context_window_exceeded: the request is an estimated {estimate} input tokens, over the \
     {limit}-token context window of model '{model}'"
)]
pub struct ContextWindowExceeded {
    pub estimate: u32,
    pub limit: u32,
    pub model: String,
}

impl ContextWindowExceeded {
    pub const ERROR_KEY: &'static str = "context_window_exceeded";
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct GuardUnavailable {
    pub message: String,
    pub retry_after_seconds: i32,
}
