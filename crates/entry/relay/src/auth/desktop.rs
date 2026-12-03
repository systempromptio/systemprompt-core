//! The desktop's person token.
//!
//! Signature, issuer and audience are not enough: the anonymous site session
//! is a first-party token too. A desktop is a signed-in person, so the claims
//! must name a user or an admin and carry no delegation (`act`), no plugin
//! scope and no caller purpose.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{SessionId, UserId};
use systemprompt_models::auth::{JwtAudience, JwtClaims, TokenAuthority, UserType};

use super::RelayAuthError;

pub const DESKTOP_AUDIENCES: &[JwtAudience] = &[JwtAudience::Bridge, JwtAudience::Api];

/// A verified desktop's person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopIdentity {
    pub user: UserId,
    pub username: String,
    pub email: String,
    pub session: Option<SessionId>,
    pub expires_at: DateTime<Utc>,
}

pub(crate) const fn person(claims: &JwtClaims) -> Result<(), RelayAuthError> {
    let custom = &claims.custom;
    if !matches!(custom.user_type, UserType::User | UserType::Admin) {
        return Err(RelayAuthError::NotAPerson);
    }
    if custom.act.is_some() || custom.plugin_id.is_some() || custom.purpose.is_some() {
        return Err(RelayAuthError::NotAPerson);
    }
    Ok(())
}

pub fn verify_desktop(
    authority: &dyn TokenAuthority,
    token: &str,
) -> Result<DesktopIdentity, RelayAuthError> {
    let claims = authority
        .verify_bearer(token, DESKTOP_AUDIENCES)
        .map_err(RelayAuthError::Rejected)?;
    person(&claims)?;
    let user = UserId::try_new(claims.registered.sub).map_err(|source| {
        tracing::debug!(error = %source, "desktop token subject is not a user id");
        RelayAuthError::Malformed
    })?;
    let expires_at = DateTime::<Utc>::from_timestamp(claims.registered.exp, 0)
        .ok_or(RelayAuthError::Malformed)?;
    Ok(DesktopIdentity {
        user,
        username: claims.custom.username,
        email: claims.custom.email,
        session: claims.custom.session_id,
        expires_at,
    })
}
