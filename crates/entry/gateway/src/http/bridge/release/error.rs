//! Typed failures of the bridge and harness release feeds and their HTTP
//! answer.
//!
//! Every bridge in the fleet reads this feed on a timer, so a resolution that
//! keeps failing is a fleet-wide update outage: an upstream failure answers
//! 502/503 through `ApiError`, which logs it at error with its full cause
//! chain while the body carries only the fixed public text. A configuration
//! answer (no build for the platform, no release, no asset) stays a 404, and
//! a caller with no credential reads one fixed 404 for all of them.
//! GitHub refusing the configured token (401, or a 403 that is not a rate
//! limit) is [`ReleaseError::TokenRejected`], a 503 naming the secret to
//! rotate, so it is not mistaken for a GitHub outage.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use systemprompt_models::api::ApiError;

use super::super::error::BridgeError;
use systemprompt_extension::router::ApiHttpError;

#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    #[error(transparent)]
    Auth(Box<BridgeError>),
    #[error("bridge releases are not configured on this gateway")]
    NotConfigured,
    #[error("harness releases are not configured on this gateway")]
    HarnessNotConfigured,
    #[error("no release channel {channel} is published")]
    UnknownChannel { channel: String },
    #[error("no published build for platform {platform}")]
    UnknownPlatform { platform: String },
    #[error("no {prefix}* release found in {repo}")]
    NoRelease { prefix: String, repo: String },
    #[error(
        "no {prefix}* release in {repo} is supported by this server ({ceiling}) within the \
         configured window {window}"
    )]
    NoCompatibleRelease {
        prefix: String,
        repo: String,
        ceiling: String,
        window: String,
    },
    #[error("pinned release {pinned} lies outside the configured window {window}")]
    PinnedOutsideWindow { pinned: String, window: String },
    #[error("release {tag} has no asset {asset}")]
    MissingAsset { tag: String, asset: String },
    #[error("no app download is available from this instance")]
    Unavailable,
    #[error("release {version} publishes no SHA256SUMS")]
    NoChecksums { version: String },
    #[error("SHA256SUMS has no entry for {asset}")]
    ChecksumMissing { asset: String },
    #[error("{stage} failed")]
    Request {
        stage: &'static str,
        #[source]
        source: reqwest::Error,
    },
    #[error("{stage} returned {status}")]
    UpstreamStatus {
        stage: &'static str,
        status: StatusCode,
    },
    #[error(
        "{stage} returned {status}: GitHub rejected the release token from secret {key}; rotate \
         that secret (bridge_releases.token_secret)"
    )]
    TokenRejected {
        stage: &'static str,
        status: StatusCode,
        key: String,
    },
    #[error("bridge release token secret {key} is not configured")]
    TokenNotConfigured { key: String },
}

impl ReleaseError {
    #[must_use]
    pub fn upstream(
        stage: &'static str,
        resp: &reqwest::Response,
        token_secret: Option<&str>,
    ) -> Self {
        let status = resp.status();
        let rate_limited = resp
            .headers()
            .get("x-ratelimit-remaining")
            .is_some_and(|remaining| remaining == "0");
        let refused = status == StatusCode::UNAUTHORIZED
            || (status == StatusCode::FORBIDDEN && !rate_limited);
        match token_secret {
            Some(key) if refused => Self::TokenRejected {
                stage,
                status,
                key: key.to_owned(),
            },
            _ => Self::UpstreamStatus { stage, status },
        }
    }

    // Why: which release is missing, and from which repository and window,
    // is for the operator's log; a caller with no credential reads
    // `Unavailable` in its place.
    #[must_use]
    pub fn for_anonymous(self) -> Self {
        match self {
            Self::NoRelease { .. }
            | Self::NoCompatibleRelease { .. }
            | Self::PinnedOutsideWindow { .. }
            | Self::MissingAsset { .. } => {
                tracing::warn!(
                    error_key = self.error_key(),
                    error = %self,
                    "anonymous app download has no release to serve"
                );
                Self::Unavailable
            },
            other => other,
        }
    }

    #[must_use]
    pub const fn status(&self) -> StatusCode {
        match self {
            Self::Auth(_) => StatusCode::UNAUTHORIZED,
            Self::NotConfigured
            | Self::HarnessNotConfigured
            | Self::UnknownChannel { .. }
            | Self::UnknownPlatform { .. }
            | Self::NoRelease { .. }
            | Self::NoCompatibleRelease { .. }
            | Self::PinnedOutsideWindow { .. }
            | Self::MissingAsset { .. }
            | Self::Unavailable => StatusCode::NOT_FOUND,
            Self::NoChecksums { .. }
            | Self::ChecksumMissing { .. }
            | Self::Request { .. }
            | Self::UpstreamStatus { .. } => StatusCode::BAD_GATEWAY,
            Self::TokenNotConfigured { .. } | Self::TokenRejected { .. } => {
                StatusCode::SERVICE_UNAVAILABLE
            },
        }
    }

    #[must_use]
    pub const fn stage(&self) -> Option<&'static str> {
        match self {
            Self::Request { stage, .. }
            | Self::UpstreamStatus { stage, .. }
            | Self::TokenRejected { stage, .. } => Some(*stage),
            _ => None,
        }
    }

    #[must_use]
    pub fn upstream_status(&self) -> Option<StatusCode> {
        match self {
            Self::UpstreamStatus { status, .. } | Self::TokenRejected { status, .. } => {
                Some(*status)
            },
            Self::Request { source, .. } => source.status(),
            _ => None,
        }
    }

    #[must_use]
    pub const fn error_key(&self) -> &'static str {
        match self {
            Self::Auth(_) => "invalid_credential",
            Self::NotConfigured => "bridge_releases_not_configured",
            Self::HarnessNotConfigured => "harness_releases_not_configured",
            Self::UnknownChannel { .. } => "release_channel_not_published",
            Self::UnknownPlatform { .. } => "platform_not_published",
            Self::NoRelease { .. } => "release_not_found",
            Self::NoCompatibleRelease { .. } => "compatible_release_not_found",
            Self::PinnedOutsideWindow { .. } => "pinned_release_outside_window",
            Self::MissingAsset { .. } => "release_asset_not_found",
            Self::Unavailable => "app_download_unavailable",
            Self::NoChecksums { .. } | Self::ChecksumMissing { .. } => {
                "release_checksum_unavailable"
            },
            Self::Request { .. } | Self::UpstreamStatus { .. } => "release_upstream_failed",
            Self::TokenRejected { .. } => "release_token_rejected",
            Self::TokenNotConfigured { .. } => "release_feed_not_ready",
        }
    }
}

impl From<BridgeError> for ReleaseError {
    fn from(err: BridgeError) -> Self {
        Self::Auth(Box::new(err))
    }
}

impl IntoResponse for ReleaseError {
    fn into_response(self) -> Response {
        let status = self.status();
        let key = self.error_key();
        let api = match self {
            Self::Auth(inner) => return ApiHttpError::from(*inner).into_response(),
            err if status == StatusCode::NOT_FOUND => {
                ApiError::not_found(err.to_string()).with_error_key(key)
            },
            err => {
                tracing::error!(
                    status = status.as_u16(),
                    error_key = key,
                    stage = err.stage().unwrap_or("-"),
                    upstream_status = err.upstream_status().map(|s| s.as_u16()),
                    error = %err,
                    "release feed failed"
                );
                ApiError::service_unavailable("Bridge release feed unavailable")
                    .with_error_key(key)
                    .with_source(err)
            },
        };
        let mut response = ApiHttpError::from(api).into_response();
        // Why: `ErrorCode` has no 502, yet an upstream GitHub failure must still
        // read as a bad gateway to clients, proxies and the access log, so the
        // typed status is restored after the envelope renders.
        *response.status_mut() = status;
        response
    }
}
