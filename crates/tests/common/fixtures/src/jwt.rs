//! Test signing keys and JWT minting helpers.
//!
//! [`test_signing_keys`] builds the [`SigningKeys`] value every test hands to
//! the context or constructor under test. The RSA key is the committed fixture
//! from [`crate::keys`] and the manifest seed is the all-zero seed the fixture
//! secrets carry, so a value built here agrees with the keys an `AppContext`
//! resolves from the bootstrapped profile.

use std::collections::BTreeMap;

use chrono::{Duration, Utc};
use jsonwebtoken::{encode, Header};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{AccessTokenId, JwtToken, SessionId, UserId};
use systemprompt_models::auth::{
    AuthenticatedUser, CustomClaims, JwtAudience, JwtClaims, Permission, RateLimitTier,
    RegisteredClaims, TokenType, UserJwtRequest, UserType,
};
use systemprompt_security::jwt::{AdminTokenParams, JwtService};
use systemprompt_security::keys::SigningKeys;

const TEST_MANIFEST_SEED: [u8; 32] = [0; 32];

pub fn test_signing_keys() -> SigningKeys {
    SigningKeys::new(
        crate::keys::test_key(crate::keys::AUTHORITY_KEY_INDEX),
        &TEST_MANIFEST_SEED,
    )
    .expect("build the fixture signing keys")
}

pub fn test_ed25519_signing_keys() -> SigningKeys {
    SigningKeys::new(crate::keys::ed25519_test_key(), &TEST_MANIFEST_SEED)
        .expect("build Ed25519 signing keys")
}

pub fn mint_admin_jwt(user_id: &UserId, email: &str, issuer: &str) -> JwtToken {
    let session = SessionId::generate();
    let params = AdminTokenParams {
        user_id,
        session_id: &session,
        email,
        issuer,
        duration: Duration::hours(1),
        client_id: None,
    };
    JwtService::generate_admin_token(&test_signing_keys(), &params).expect("mint admin jwt")
}

pub fn mint_bridge_jwt(user_id: &UserId, email: &str, issuer: &str) -> JwtToken {
    mint_bridge_jwt_for(user_id, email, issuer, None)
}

// A bridge JWT whose signed `purpose` claim is `purpose`, as the bridge PAT
// exchange mints for a purpose-bound key.
pub fn mint_bridge_jwt_for(
    user_id: &UserId,
    email: &str,
    issuer: &str,
    purpose: Option<String>,
) -> JwtToken {
    let session = SessionId::generate();
    let now = Utc::now();
    let expiry = now + Duration::hours(1);

    let claims = JwtClaims {
        registered: RegisteredClaims {
            sub: user_id.to_string(),
            iat: now.timestamp(),
            exp: expiry.timestamp(),
            nbf: Some(now.timestamp()),
            iss: issuer.to_owned(),
            aud: JwtAudience::standard(),
            jti: uuid::Uuid::new_v4().to_string(),
        },
        custom: CustomClaims {
            scope: vec![Permission::User],
            username: email.to_owned(),
            email: email.to_owned(),
            user_type: UserType::User,
            roles: vec!["user".to_owned()],
            attributes: BTreeMap::new(),
            client_id: None,
            token_type: TokenType::Bearer,
            auth_time: now.timestamp(),
            session_id: Some(session),
            rate_limit_tier: Some(RateLimitTier::User),
            plugin_id: None,
            act: None,
            purpose,
            interaction: None,
            browser_session: false,
            ui_session: false,
        },
    };

    let keys = test_signing_keys();
    let mut header = Header::new(keys.algorithm().jwt());
    header.kid = Some(keys.active_kid().to_owned());
    let token = encode(&header, &claims, keys.encoding_key()).expect("encode bridge jwt");
    JwtToken::new(token)
}

pub fn test_token_authority(
    issuer: &str,
) -> std::sync::Arc<dyn systemprompt_models::auth::TokenAuthority> {
    std::sync::Arc::new(systemprompt_security::DeploymentTokenAuthority::new(
        test_signing_keys(),
        issuer,
    ))
}

// The `Cookie` header a browser signed in through the web login sends: the
// token `mint_browser_session` mints (a browser session with no client id) for
// `user`, whose sign-in was `signed_in_ago_secs` ago, over a live session row.
pub async fn browser_session_cookie(
    pool: &DbPool,
    user: &UserId,
    signed_in_ago_secs: i64,
) -> anyhow::Result<String> {
    session_cookie_with(pool, user, signed_in_ago_secs, |_| {}).await
}

// The same cookie with the mint request changed by `edit` first, for a token
// that is deliberately not the web login's.
pub async fn session_cookie_with(
    pool: &DbPool,
    user: &UserId,
    signed_in_ago_secs: i64,
    edit: impl FnOnce(&mut UserJwtRequest),
) -> anyhow::Result<String> {
    let email: String = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
        .bind(user.as_str())
        .fetch_one(pool.write_pool().as_ref())
        .await?;
    let session_id = SessionId::generate();
    crate::credential::seed_user_session(pool, user, &session_id).await?;
    let permissions = vec![Permission::User];
    let mut request = UserJwtRequest {
        user: AuthenticatedUser::new_with_roles(
            user.clone(),
            email.clone(),
            email,
            permissions.clone(),
            vec!["user".to_owned()],
        ),
        session_id,
        jti: AccessTokenId::generate(),
        permissions,
        audience: JwtAudience::standard(),
        ttl: Duration::hours(1),
        client_id: None,
        purpose: None,
        plugin_id: None,
        interaction: None,
        browser_session: true,
        ui_session: false,
        auth_time: Some(Utc::now().timestamp() - signed_in_ago_secs),
    };
    edit(&mut request);
    let token = test_token_authority(crate::app_context::FIXTURE_JWT_ISSUER)
        .mint_user_jwt(&request)
        .map_err(|e| anyhow::anyhow!("mint browser session token: {e}"))?;
    Ok(format!("access_token={token}"))
}

pub fn test_oauth_signing() -> systemprompt_oauth::OAuthSigning {
    systemprompt_oauth::OAuthSigning {
        keys: test_signing_keys(),
        authority: test_token_authority(crate::app_context::FIXTURE_JWT_ISSUER),
    }
}

pub fn mint_mcp_hop(
    server: &systemprompt_identifiers::McpServerId,
    user: systemprompt_models::auth::AuthenticatedUser,
    mcp_session: Option<&str>,
    issuer: &str,
) -> String {
    let identity = systemprompt_models::auth::McpHopIdentity {
        user_id: user.id.clone(),
        user_type: systemprompt_models::auth::UserType::from_permissions(&user.permissions),
        user: Some(user),
        session_id: SessionId::generate(),
        client_id: None,
        act_chain: Vec::new(),
        purpose: None,
        interaction: None,
        mcp_session: mcp_session.map(str::to_owned),
        credential_exp: None,
        execution: None,
    };
    mint_mcp_hop_identity(server, &identity, issuer)
}

pub fn mint_mcp_hop_identity(
    server: &systemprompt_identifiers::McpServerId,
    identity: &systemprompt_models::auth::McpHopIdentity,
    issuer: &str,
) -> String {
    test_token_authority(issuer)
        .mint_mcp_hop(server, identity)
        .expect("mint mcp hop token")
}

pub fn fixture_caller_verification() -> systemprompt_mcp::CallerVerification {
    systemprompt_mcp::CallerVerification::new(
        systemprompt_security::keys::VerificationKeyring::new(fixture_verification_keys())
            .expect("fixture verification keyring"),
        crate::bootstrap::FIXTURE_EXTERNAL_URL,
    )
}

pub fn fixture_hop_identity(
    ctx: &systemprompt_models::RequestContext,
) -> systemprompt_models::auth::McpHopIdentity {
    systemprompt_models::auth::McpHopIdentity {
        user_id: ctx.user_id().clone(),
        user: ctx.user.clone(),
        session_id: ctx.session_id().clone(),
        user_type: ctx.auth.user_type,
        client_id: ctx.client_id().cloned(),
        act_chain: ctx.act_chain().to_vec(),
        purpose: ctx.caller_purpose().map(str::to_owned),
        interaction: None,
        mcp_session: None,
        credential_exp: ctx.token_exp(),
        execution: Some(systemprompt_models::auth::McpHopExecution::of(ctx)),
    }
}

pub fn fixture_verified_caller(
    server: &systemprompt_identifiers::McpServerId,
    ctx: &systemprompt_models::RequestContext,
) -> systemprompt_extension::mcp::VerifiedCaller {
    let identity = fixture_hop_identity(ctx);
    let token = test_token_authority(crate::bootstrap::FIXTURE_EXTERNAL_URL)
        .mint_mcp_hop(server, &identity)
        .expect("mint mcp hop token");
    systemprompt_extension::mcp::VerifiedCaller::presented(
        JwtToken::new(token),
        identity.bind(ctx.clone()),
    )
}

pub fn fixture_verification_keys() -> systemprompt_security::keys::TokenVerificationKeys {
    test_signing_keys().verification_keys().clone()
}

pub fn fixture_health_probe() -> systemprompt_mcp::services::health_probe::HealthProbe {
    systemprompt_mcp::services::health_probe::HealthProbe::Handshake(
        systemprompt_mcp::services::health_probe::HealthHop::new(
            test_signing_keys().clone(),
            crate::bootstrap::FIXTURE_EXTERNAL_URL,
        ),
    )
}

pub fn fixture_mcp_spawn() -> systemprompt_mcp::McpSpawn {
    systemprompt_mcp::McpSpawn {
        spawner: crate::test_spawner(),
        secrets: crate::ensure_test_secrets_bootstrap(),
        verification_keys: fixture_verification_keys(),
        health: systemprompt_mcp::services::health_probe::HealthHop::new(
            test_signing_keys().clone(),
            crate::bootstrap::FIXTURE_EXTERNAL_URL,
        ),
    }
}

// The kernel's request authenticator over `db`, the fixture keys and issuer
// and the jti revocation table: a token passes only for a live user row, a
// live session row issued to that user and a jti that is not revoked.
pub fn fixture_request_authenticator(
    db: &DbPool,
) -> systemprompt_models::auth::DynRequestAuthenticator {
    let epochs = systemprompt_traits::CacheEpochs::new();
    std::sync::Arc::new(systemprompt_security::JwtRequestAuthenticator::new(
        systemprompt_security::JwtRequestAuthenticatorParts {
            sessions: std::sync::Arc::new(systemprompt_users::SessionRepository::new(db)),
            users: std::sync::Arc::new(systemprompt_users::UserService::new(std::sync::Arc::new(
                systemprompt_users::UserRepository::new(db),
            ))),
            revocations: std::sync::Arc::new(
                systemprompt_oauth::repository::JtiRevocationChecker::new(db, epochs.view()),
            ),
            issuer: crate::FIXTURE_JWT_ISSUER.to_owned(),
            keyring: test_signing_keys().keyring().clone(),
            anonymous_gateway: false,
        },
    ))
}
