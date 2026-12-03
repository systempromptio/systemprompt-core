//! The relay's HTTP refusals. Each variant decides its status and its stable
//! `error` key; handlers propagate with `?`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use systemprompt_relay::RelayStoreError;

use crate::accounts::RelayAccountsError;
use crate::auth::RelayAuthError;
use crate::wire::RelayErrorBody;

/// A relay route's refusal.
#[derive(Debug, thiserror::Error)]
pub enum RelayHttpError {
    #[error("authentication failed")]
    Auth(#[from] RelayAuthError),
    #[error("bad request: {0}")]
    BadRequest(&'static str),
    #[error("not found")]
    NotFound,
    #[error("the pairing token was already used")]
    PairingUsed,
    #[error("the pairing token has expired")]
    PairingExpired,
    #[error("the pairing token is unknown")]
    PairingUnknown,
    #[error("the person has reached the device limit")]
    DeviceLimit,
    #[error("the peer id is already paired")]
    PeerTaken,
    #[error("too many open pairings")]
    TooManyPairings,
    #[error("the relay is at its tunnel limit")]
    Overloaded,
    #[error("a desktop is removed by signing it out, not by revoking it")]
    DesktopNotRevocable,
    #[error("the code is unknown, expired, already used or not for this verifier")]
    InvalidGrant,
    #[error("token signing failed")]
    Signing,
    #[error("relay store failure")]
    Store(#[from] RelayStoreError),
}

impl From<RelayAccountsError> for RelayHttpError {
    fn from(error: RelayAccountsError) -> Self {
        Self::Auth(RelayAuthError::Accounts(error))
    }
}

impl RelayHttpError {
    #[must_use]
    pub const fn status(&self) -> StatusCode {
        match self {
            Self::Auth(error) => error.status(),
            Self::BadRequest(_) | Self::InvalidGrant => StatusCode::BAD_REQUEST,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::PairingUsed | Self::PairingExpired | Self::PairingUnknown => StatusCode::GONE,
            Self::DeviceLimit | Self::PeerTaken | Self::DesktopNotRevocable => StatusCode::CONFLICT,
            Self::TooManyPairings => StatusCode::TOO_MANY_REQUESTS,
            Self::Overloaded => StatusCode::SERVICE_UNAVAILABLE,
            Self::Store(_) | Self::Signing => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    #[must_use]
    pub const fn key(&self) -> &'static str {
        match self {
            Self::Auth(error) => error.key(),
            Self::BadRequest(_) => "bad_request",
            Self::NotFound => "not_found",
            Self::PairingUsed => "pairing_used",
            Self::PairingExpired => "pairing_expired",
            Self::PairingUnknown => "pairing_unknown",
            Self::DeviceLimit => "device_limit",
            Self::PeerTaken => "peer_taken",
            Self::DesktopNotRevocable => "desktop_not_revocable",
            Self::TooManyPairings => "too_many_pairings",
            Self::Overloaded => "overloaded",
            Self::InvalidGrant => "invalid_grant",
            Self::Store(_) | Self::Signing => "internal",
        }
    }
}

impl IntoResponse for RelayHttpError {
    fn into_response(self) -> Response {
        let status = self.status();
        let internal = status.is_server_error() && !matches!(self, Self::Overloaded);
        if internal {
            tracing::error!(error = ?self, "relay request failed");
        }
        let message = if internal {
            "internal error".to_owned()
        } else {
            self.to_string()
        };
        let body = RelayErrorBody {
            error: self.key().to_owned(),
            message,
        };
        let mut response = (status, Json(body)).into_response();
        if matches!(self, Self::Overloaded) {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        }
        response
    }
}
