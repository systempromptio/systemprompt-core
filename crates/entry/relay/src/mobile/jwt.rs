//! The phone's short-lived token.
//!
//! Issued by the deployment's token authority for one device of an active
//! person, for one hour. Its only audience is `relay-mobile` and it carries
//! the `relay-mobile` purpose, so the session middleware, the bridge and MCP
//! routes and the relay's desktop routes all refuse it. The device id travels
//! as the session id, so a revoked device's token is refused before it
//! expires.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AccessTokenId, SessionId, UserId};
use systemprompt_models::auth::{
    AuthenticatedUser, JwtAudience, Permission, TokenAuthority, TokenError, UserJwtRequest,
    UserType,
};
use systemprompt_relay::ids::RelayDeviceId;
use systemprompt_relay::store::MobileAccount;

use crate::auth::RelayAuthError;

pub const MOBILE_AUDIENCE: &str = "relay-mobile";
pub const MOBILE_PURPOSE: &str = "relay-mobile";
pub const JWT_TTL: chrono::Duration = chrono::Duration::hours(1);

/// A token just issued and its lifetime in seconds.
#[derive(Debug, Clone)]
pub struct MobileToken {
    pub token: String,
    pub expires_in: i64,
}

/// What a verified phone token names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobileIdentity {
    pub user: UserId,
    pub device: RelayDeviceId,
    pub email: String,
    pub name: String,
    pub expires_at: DateTime<Utc>,
}

fn audience() -> Vec<JwtAudience> {
    vec![JwtAudience::Resource(MOBILE_AUDIENCE.to_owned())]
}

pub fn mint(
    authority: &dyn TokenAuthority,
    account: &MobileAccount,
    device: RelayDeviceId,
) -> Result<MobileToken, TokenError> {
    let permissions = vec![Permission::User];
    let token = authority.mint_user_jwt(&UserJwtRequest {
        user: AuthenticatedUser::new_with_roles(
            account.user.clone(),
            account.name.clone(),
            account.email.clone(),
            permissions.clone(),
            account.roles.clone(),
        ),
        session_id: SessionId::new(device.to_string()),
        jti: AccessTokenId::generate(),
        permissions,
        audience: audience(),
        ttl: JWT_TTL,
        client_id: None,
        purpose: Some(MOBILE_PURPOSE.to_owned()),
        plugin_id: None,
        interaction: None,
        browser_session: false,
        ui_session: false,
        auth_time: None,
    })?;
    Ok(MobileToken {
        token,
        expires_in: JWT_TTL.num_seconds(),
    })
}

pub fn verify(
    authority: &dyn TokenAuthority,
    token: &str,
) -> Result<MobileIdentity, RelayAuthError> {
    let claims = authority
        .verify_bearer(token, &audience())
        .map_err(RelayAuthError::Rejected)?;
    let custom = &claims.custom;
    if custom.purpose.as_deref() != Some(MOBILE_PURPOSE)
        || custom.user_type != UserType::User
        || custom.act.is_some()
        || custom.plugin_id.is_some()
    {
        return Err(RelayAuthError::NotAPerson);
    }
    let device: RelayDeviceId = custom
        .session_id
        .as_ref()
        .ok_or(RelayAuthError::Malformed)?
        .as_str()
        .parse()
        .map_err(|_not_a_device| RelayAuthError::Malformed)?;
    let user = UserId::try_new(claims.registered.sub).map_err(|_bad| RelayAuthError::Malformed)?;
    let expires_at = DateTime::<Utc>::from_timestamp(claims.registered.exp, 0)
        .ok_or(RelayAuthError::Malformed)?;
    Ok(MobileIdentity {
        user,
        device,
        email: claims.custom.email,
        name: claims.custom.username,
        expires_at,
    })
}
