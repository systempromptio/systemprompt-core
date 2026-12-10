//! Who is on a socket or a request.
//!
//! Desktops present the person's own token (audience `bridge` or `api`),
//! verified by the deployment's token authority. Phones present a device
//! credential, checked by the chain of [`DeviceVerifier`]s: the first
//! verifier that recognises the token decides.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod desktop;
pub mod device;

use axum::http::{HeaderMap, StatusCode, header};
use systemprompt_models::auth::TokenError;
use systemprompt_relay::RelayStoreError;

use crate::accounts::RelayAccountsError;

pub use desktop::{DESKTOP_AUDIENCES, DesktopIdentity, verify_desktop};
pub use device::{
    DeviceAccounts, DeviceCredentialVerifier, DeviceVerifier, MobileCredentialVerifier,
    VerifiedDevice, verify_device,
};

/// Why a caller is not admitted.
#[derive(Debug, thiserror::Error)]
pub enum RelayAuthError {
    #[error("no bearer token")]
    Missing,
    #[error("the bearer token is malformed")]
    Malformed,
    #[error("the token was rejected")]
    Rejected(#[source] TokenError),
    #[error("unknown or revoked device credential")]
    UnknownDevice,
    #[error("the account no longer exists")]
    UnknownUser,
    #[error("the token does not belong to a signed-in person")]
    NotAPerson,
    #[error("the token has expired")]
    Expired,
    #[error("the credential could not be checked")]
    Store(#[from] RelayStoreError),
    #[error("the account could not be checked")]
    Accounts(#[from] RelayAccountsError),
}

impl RelayAuthError {
    #[must_use]
    pub const fn status(&self) -> StatusCode {
        match self {
            Self::Store(_) | Self::Accounts(_) => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::UNAUTHORIZED,
        }
    }

    #[must_use]
    pub const fn key(&self) -> &'static str {
        match self {
            Self::Store(_) | Self::Accounts(_) => "internal",
            _ => "unauthorized",
        }
    }
}

pub fn bearer(headers: &HeaderMap) -> Result<&str, RelayAuthError> {
    let value = headers
        .get(header::AUTHORIZATION)
        .ok_or(RelayAuthError::Missing)?
        .to_str()
        .map_err(|source| {
            tracing::debug!(error = %source, "authorization header is not ASCII");
            RelayAuthError::Malformed
        })?;
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .ok_or(RelayAuthError::Malformed)?
        .trim();
    if token.is_empty() {
        return Err(RelayAuthError::Missing);
    }
    Ok(token)
}
