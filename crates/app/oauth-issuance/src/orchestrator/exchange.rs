//! Grants that mint tokens without an authorization code: RFC 8693
//! token-exchange, the RFC 7523 jwt-bearer ID-JAG redemption, and
//! client-credentials.
//!
//! Client-credentials has no subject token and no person in the loop: the
//! client's own authentication is the only proof. It is issued only to a
//! client that authenticates with a secret and registered the grant.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ClientId, PluginId};
use systemprompt_oauth::services::validation::id_jag::ID_JAG_TOKEN_TYPE;
use systemprompt_oauth::services::validation::validate_client_credentials;
use systemprompt_oauth::{GrantType, OAuthClient, TokenAuthMethod};

use super::TokenIssuanceOrchestrator;
use crate::client_credentials::{
    ClientCredentialsError, ClientTokenOptions, generate_client_tokens,
};
use crate::token_exchange::{ExchangeContext, TokenExchangeRequest, handle_token_exchange};
use crate::validation::{extract_required_field, parse_required_identifier};
use crate::{IssuanceError, IssuanceResult, RequestOrigin, TokenRequest, TokenResponse};

impl TokenIssuanceOrchestrator<'_> {
    async fn authenticated_client(&self, request: &TokenRequest) -> IssuanceResult<OAuthClient> {
        let client_id = parse_required_identifier(
            request.client_id.as_deref(),
            "client_id",
            ClientId::try_new,
        )?;
        Ok(
            validate_client_credentials(self.repo(), &client_id, request.client_secret.as_deref())
                .await?,
        )
    }

    pub(super) async fn token_exchange(
        &self,
        request: TokenRequest,
        origin: RequestOrigin<'_>,
    ) -> IssuanceResult<TokenResponse> {
        let subject_token =
            extract_required_field(request.subject_token.as_deref(), "subject_token")?;
        let subject_token_type =
            extract_required_field(request.subject_token_type.as_deref(), "subject_token_type")?;
        let client_id = self.authenticated_client(&request).await?.client_id;

        let exchange = TokenExchangeRequest {
            subject_token,
            subject_token_type,
            actor_token: request.actor_token.as_deref(),
            actor_token_type: request.actor_token_type.as_deref(),
            requested_token_type: request.requested_token_type.as_deref(),
            scope: request.scope.as_deref(),
            audience: request.audience.as_deref(),
            resource: request.resource.as_deref(),
        };

        let response = handle_token_exchange(
            &client_id,
            exchange,
            origin,
            self.state,
            ExchangeContext {
                jwks: self.jwks,
                config: self.config,
            },
        )
        .await?;

        tracing::info!(
            grant_type = "urn:ietf:params:oauth:grant-type:token-exchange",
            client_id = %client_id,
            scope = %response.scope.as_deref().unwrap_or(""),
            "Token exchanged"
        );

        Ok(response)
    }

    pub(super) async fn jwt_bearer(
        &self,
        request: TokenRequest,
        origin: RequestOrigin<'_>,
    ) -> IssuanceResult<TokenResponse> {
        let assertion = extract_required_field(request.assertion.as_deref(), "assertion")?;
        let client_id = self.authenticated_client(&request).await?.client_id;

        let exchange = TokenExchangeRequest {
            subject_token: assertion,
            subject_token_type: ID_JAG_TOKEN_TYPE,
            scope: request.scope.as_deref(),
            audience: request.audience.as_deref(),
            resource: request.resource.as_deref(),
            ..Default::default()
        };

        let response = handle_token_exchange(
            &client_id,
            exchange,
            origin,
            self.state,
            ExchangeContext {
                jwks: self.jwks,
                config: self.config,
            },
        )
        .await?;

        tracing::info!(
            grant_type = "urn:ietf:params:oauth:grant-type:jwt-bearer",
            client_id = %client_id,
            scope = %response.scope.as_deref().unwrap_or(""),
            "ID-JAG redeemed"
        );

        Ok(response)
    }

    pub(super) async fn client_credentials(
        &self,
        request: TokenRequest,
        origin: RequestOrigin<'_>,
    ) -> IssuanceResult<TokenResponse> {
        let client = self.authenticated_client(&request).await?;
        require_machine_grant(&client)?;
        let client_id = client.client_id;

        let options = ClientTokenOptions {
            scope: request.scope.as_deref(),
            plugin_id: request.plugin_id.as_deref().map(PluginId::new),
            audience: request.audience.as_deref(),
        };
        let token_response =
            generate_client_tokens(&client_id, origin, self.state, self.config, options)
                .await
                .map_err(|e| map_client_credentials_error(&client_id, e))?;

        tracing::info!(
            grant_type = "client_credentials",
            client_id = %client_id,
            scope = %token_response.scope.as_deref().unwrap_or(""),
            token_type = %token_response.token_type,
            expires_in = token_response.expires_in,
            "Token issued"
        );

        Ok(token_response)
    }
}

fn require_machine_grant(client: &OAuthClient) -> IssuanceResult<()> {
    let grant_type = GrantType::ClientCredentials.as_str();
    let authenticates = client.token_endpoint_auth_method != TokenAuthMethod::None.as_str();
    let registered = client.grant_types.iter().any(|g| g == grant_type);
    if authenticates && registered {
        return Ok(());
    }
    tracing::warn!(
        client_id = %client.client_id,
        auth_method = %client.token_endpoint_auth_method,
        registered,
        "client_credentials refused: the client cannot authenticate or did not register the grant"
    );
    Err(IssuanceError::UnauthorizedClient { grant_type })
}

fn map_client_credentials_error(
    client_id: &ClientId,
    error: ClientCredentialsError,
) -> IssuanceError {
    tracing::warn!(
        client_id = %client_id,
        error = %error,
        "client_credentials token generation failed"
    );
    match error {
        ClientCredentialsError::ClientNotFound
        | ClientCredentialsError::OwnerNotFound
        | ClientCredentialsError::OwnerInactive => IssuanceError::InvalidClient,
        ClientCredentialsError::InvalidScope { reason } => {
            IssuanceError::InvalidScope { message: reason }
        },
        ClientCredentialsError::UnparseableScope(_) => IssuanceError::InvalidScope {
            message: "scope contains an unknown permission".to_owned(),
        },
        ClientCredentialsError::HookScopeRequiresHookAudience => IssuanceError::InvalidScope {
            message: "hook scopes require audience=hook on the token request".to_owned(),
        },
        ClientCredentialsError::InvalidAudience { audience } => IssuanceError::InvalidTarget {
            message: format!("'{audience}' not in allowed audiences"),
        },
        ClientCredentialsError::UnknownAudience { audience, .. } => IssuanceError::InvalidTarget {
            message: format!("'{audience}' is not a known audience"),
        },
        err @ (ClientCredentialsError::UserProviderUnavailable(_)
        | ClientCredentialsError::SessionCreate(_)
        | ClientCredentialsError::JwtSign(_)) => {
            IssuanceError::server("Client credentials token generation failed", err)
        },
    }
}
