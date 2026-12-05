//! Grant-type dispatch for the token endpoint.
//!
//! [`TokenIssuanceOrchestrator`] parses `grant_type` and runs the matching
//! flow: authorization-code redemption and refresh-token rotation (`grants`,
//! with the device binding of a device-link refresh in `device_bound`),
//! and the client-credentials, RFC 8693 token-exchange and RFC 7523
//! jwt-bearer flows (`exchange`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod device_bound;
mod exchange;
mod grants;

use crate::surface::IdentityConfigView;
use std::sync::Arc;
use systemprompt_oauth::repository::OAuthRepository;
use systemprompt_oauth::{GrantType, OAuthState};

use crate::token_exchange::JwksCache;
use crate::{IssuanceError, IssuanceResult, RequestOrigin, TokenRequest, TokenResponse};

/// Issues tokens for one token-endpoint request against the OAuth state.
#[derive(Debug, Clone, Copy)]
pub struct TokenIssuanceOrchestrator<'a> {
    state: &'a OAuthState,
    jwks: &'a JwksCache,
    config: &'a Arc<IdentityConfigView>,
}

impl<'a> TokenIssuanceOrchestrator<'a> {
    pub const fn new(
        state: &'a OAuthState,
        jwks: &'a JwksCache,
        config: &'a Arc<IdentityConfigView>,
    ) -> Self {
        Self {
            state,
            jwks,
            config,
        }
    }

    pub async fn issue(
        &self,
        request: TokenRequest,
        origin: RequestOrigin<'_>,
    ) -> IssuanceResult<TokenResponse> {
        let grant_type = request
            .grant_type
            .parse::<GrantType>()
            .map_err(|_unknown| IssuanceError::UnsupportedGrantType {
                grant_type: request.grant_type.clone(),
            })?;
        match grant_type {
            GrantType::AuthorizationCode => self.authorization_code(request, origin).await,
            GrantType::RefreshToken => self.refresh_token(request, origin).await,
            GrantType::ClientCredentials => self.client_credentials(request, origin).await,
            GrantType::TokenExchange => self.token_exchange(request, origin).await,
            GrantType::JwtBearer => self.jwt_bearer(request, origin).await,
        }
    }

    const fn repo(&self) -> &OAuthRepository {
        self.state.oauth_repository()
    }
}
