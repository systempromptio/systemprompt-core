//! JWT minting service.
//!
//! Produces administrator-scoped tokens for the bridge management
//! plane and CLI bootstrap flows. Session-scoped tokens are minted by
//! [`crate::session::SessionGenerator`] instead.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{Duration, Utc};
use std::collections::BTreeMap;
use systemprompt_identifiers::{ClientId, JwtToken, SessionId, UserId};
use systemprompt_models::auth::{
    CustomClaims, JwtAudience, JwtClaims, Permission, RateLimitTier, RegisteredClaims, TokenType,
    UserType,
};

use crate::error::{JwtError, JwtResult};
use crate::jwt::encode_first_party;
use crate::keys::SigningKeys;

#[derive(Debug)]
pub struct AdminTokenParams<'a> {
    pub user_id: &'a UserId,
    pub session_id: &'a SessionId,
    pub email: &'a str,
    pub issuer: &'a str,
    pub duration: Duration,
    pub client_id: Option<&'a ClientId>,
}

#[derive(Copy, Clone, Debug)]
pub struct JwtService;

impl JwtService {
    pub fn generate_admin_token(
        keys: &SigningKeys,
        params: &AdminTokenParams<'_>,
    ) -> JwtResult<JwtToken> {
        if !crate::jwt::within_max_lifetime(params.duration) {
            return Err(JwtError::InvalidLifetime {
                seconds: params.duration.num_seconds(),
            });
        }
        let now = Utc::now();
        let expiry = now + params.duration;

        let claims = JwtClaims {
            registered: RegisteredClaims {
                sub: params.user_id.to_string(),
                iat: now.timestamp(),
                exp: expiry.timestamp(),
                nbf: Some(now.timestamp()),
                iss: params.issuer.to_owned(),
                aud: JwtAudience::standard(),
                jti: uuid::Uuid::new_v4().to_string(),
            },
            custom: CustomClaims {
                scope: vec![Permission::Admin],
                username: params.email.to_owned(),
                email: params.email.to_owned(),
                user_type: UserType::Admin,
                roles: vec!["admin".to_owned(), "user".to_owned()],
                attributes: BTreeMap::new(),
                client_id: params.client_id.cloned(),
                token_type: TokenType::Bearer,
                auth_time: now.timestamp(),
                session_id: Some(params.session_id.clone()),
                rate_limit_tier: Some(RateLimitTier::Admin),
                plugin_id: None,
                act: None,
                purpose: None,
                interaction: None,
                browser_session: false,
                ui_session: false,
            },
        };

        let token = encode_first_party(keys, &claims).map_err(JwtError::from)?;

        Ok(JwtToken::new(token))
    }
}
