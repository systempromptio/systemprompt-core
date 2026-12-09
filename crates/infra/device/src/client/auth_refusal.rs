//! What a refused call means for the person: signed out, one route refused
//! while the account stays signed in, or forbidden.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::client::credentials::CredentialError;
use crate::client::error::ClientError;

/// What a refused call means for the person: the account is signed out, one
/// route refused the request while the account stays signed in, or the
/// instance forbids the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthRefusal {
    SignedOut,
    RouteRefused,
    Forbidden,
}

impl ClientError {
    #[must_use]
    pub fn auth_refusal(&self) -> Option<AuthRefusal> {
        match self {
            Self::Credential(CredentialError::SignedOut | CredentialError::Refused) => {
                Some(AuthRefusal::SignedOut)
            },
            Self::Credential(CredentialError::Mint(inner)) => inner.auth_refusal(),
            Self::RouteRefused { .. }
            | Self::Unauthorized { .. }
            | Self::SessionMismatch { .. } => Some(AuthRefusal::RouteRefused),
            Self::Forbidden { .. } => Some(AuthRefusal::Forbidden),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_route_refused(&self) -> bool {
        matches!(self, Self::RouteRefused { .. })
    }
}
