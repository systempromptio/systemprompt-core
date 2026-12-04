//! The JWTs a bridge exchange mints.
//!
//! Every exchange mints the bridge token for the bridge and MCP audiences. A
//! first-party bridge exchange without a caller purpose also mints a device
//! token for the bridge device audience. A token is interactive only when
//! the exchange is interactive and carries no purpose.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Duration as ChronoDuration;
use systemprompt_identifiers::{AccessTokenId, ClientId, SessionId};
use systemprompt_models::auth::{AuthenticatedUser, JwtAudience, TokenInteraction};
use systemprompt_models::documents::BRIDGE_DEVICE_AUDIENCE;

use crate::error::OauthResult as Result;
use crate::services::generation::{JwtConfig, JwtSigningParams, generate_jwt};

pub(super) struct TokenGrant<'a> {
    pub(super) client_id: &'a ClientId,
    pub(super) ttl_seconds: u64,
    pub(super) purpose: Option<String>,
    pub(super) interactive: bool,
}

pub(super) struct MintedTokens {
    pub(super) token: String,
    pub(super) device_token: Option<String>,
}

pub(super) fn mint_bridge_tokens(
    auth_user: &AuthenticatedUser,
    session_id: &SessionId,
    signing: &JwtSigningParams<'_>,
    grant: TokenGrant<'_>,
) -> Result<MintedTokens> {
    let ttl = ChronoDuration::seconds(i64::try_from(grant.ttl_seconds).unwrap_or(i64::MAX));
    let interaction =
        (grant.interactive && grant.purpose.is_none()).then_some(TokenInteraction::Interactive);
    let device_config = (*grant.client_id == ClientId::bridge() && grant.purpose.is_none())
        .then(|| device_jwt_config(auth_user, ttl, interaction));
    let config = build_bridge_jwt_config(auth_user, ttl, grant.purpose, interaction);
    let mint = |config: JwtConfig| {
        generate_jwt(
            auth_user,
            config,
            AccessTokenId::generate(),
            session_id,
            signing,
        )
    };
    let token = mint(config)?;
    let device_token = device_config.map(mint).transpose()?;
    Ok(MintedTokens {
        token,
        device_token,
    })
}

fn device_jwt_config(
    auth_user: &AuthenticatedUser,
    ttl: ChronoDuration,
    interaction: Option<TokenInteraction>,
) -> JwtConfig {
    JwtConfig {
        audience: vec![JwtAudience::Resource(BRIDGE_DEVICE_AUDIENCE.to_owned())],
        ..build_bridge_jwt_config(auth_user, ttl, None, interaction)
    }
}

fn build_bridge_jwt_config(
    auth_user: &AuthenticatedUser,
    ttl: ChronoDuration,
    purpose: Option<String>,
    interaction: Option<TokenInteraction>,
) -> JwtConfig {
    JwtConfig {
        permissions: auth_user.permissions().to_vec(),
        audience: vec![JwtAudience::Bridge, JwtAudience::Mcp],
        expires_in: ttl,
        resource: None,
        plugin_id: None,
        client_id: Some(ClientId::bridge()),
        purpose,
        interaction,
        browser_session: false,
        ui_session: false,
        auth_time: None,
    }
}
