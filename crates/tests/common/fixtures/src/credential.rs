//! End-to-end credential fixtures.
//!
//! [`seed_admin_credential`] / [`seed_bridge_credential`] insert a user row,
//! an active `user_sessions` row, and mint a JWT whose `sub` and `session_id`
//! claims match — the three things every gateway / auth path checks. Tests
//! that just need "a credential that decode_for_gateway will accept" can
//! reach happy-path 200 in one call instead of stitching primitives together
//! and accepting `200 || 401 || 500`.

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::{Duration, Utc};
use jsonwebtoken::{encode, Header};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{JwtToken, SessionId, UserId};
use systemprompt_models::auth::{
    CustomClaims, JwtAudience, JwtClaims, Permission, RateLimitTier, RegisteredClaims, TokenType,
    UserType,
};
use uuid::Uuid;

use crate::jwt::test_signing_keys;

#[derive(Debug, Clone)]
pub struct AuthedFixture {
    pub user_id: UserId,
    pub session_id: SessionId,
    pub email: String,
    pub jwt: JwtToken,
}

pub async fn seed_user_row(pool: &DbPool, user_id: &UserId, email: &str) -> Result<()> {
    let p = pool.pool();
    let uid = user_id.as_str();
    sqlx::query!(
        "INSERT INTO users (id, name, email) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        uid,
        uid,
        email,
    )
    .execute(p.as_ref())
    .await
    .map_err(|e| anyhow::anyhow!("seed user: {e}"))?;
    Ok(())
}

pub async fn seed_user_row_with_roles(
    pool: &DbPool,
    user_id: &UserId,
    email: &str,
    roles: &[String],
) -> Result<()> {
    let p = pool.pool();
    let uid = user_id.as_str();
    sqlx::query!(
        "INSERT INTO users (id, name, email, roles) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
        uid,
        uid,
        email,
        roles,
    )
    .execute(p.as_ref())
    .await
    .map_err(|e| anyhow::anyhow!("seed user with roles: {e}"))?;
    Ok(())
}

/// The profile's `system_admin_username` row: the fixture profile names
/// `testadmin`, so every context build needs this one shared row by contract.
///
/// Owner-scoped tests mint their own owners with [`seed_fixture_owners`].
pub const FIXTURE_SYSTEM_ADMIN_USERNAME: &str = "testadmin";
pub const FIXTURE_SYSTEM_ADMIN_EMAIL: &str = "testadmin@localhost.localdomain";

pub async fn seed_fixture_system_admin(pool: &DbPool) -> Result<()> {
    let p = pool.pool();
    let id = Uuid::new_v4().to_string();
    sqlx::query!(
        "INSERT INTO users (id, name, email, roles)
         VALUES ($1, 'testadmin', 'testadmin@localhost.localdomain', ARRAY['admin', 'user'])
         ON CONFLICT (email) DO UPDATE
           SET name = 'testadmin', status = 'active', roles = ARRAY['admin', 'user']",
        id,
    )
    .execute(p.as_ref())
    .await
    .map_err(|e| anyhow::anyhow!("seed fixture system admin: {e}"))?;
    Ok(())
}

pub async fn seed_user_session(
    pool: &DbPool,
    user_id: &UserId,
    session_id: &SessionId,
) -> Result<()> {
    let p = pool.pool();
    sqlx::query!(
        "INSERT INTO user_sessions (session_id, user_id, session_source) VALUES ($1, $2, \
         'bridge') ON CONFLICT (session_id) DO UPDATE SET user_id = EXCLUDED.user_id, revoked_at \
         = NULL",
        session_id.as_str(),
        user_id.as_str(),
    )
    .execute(p.as_ref())
    .await
    .map_err(|e| anyhow::anyhow!("seed session: {e}"))?;
    Ok(())
}

/// A user token for `fixture`'s user and session, with its claims changed by
/// `edit` before signing.
fn mint_edited(fixture: &AuthedFixture, edit: impl FnOnce(&mut JwtClaims)) -> JwtToken {
    mint_claims(
        claims_for(
            &fixture.user_id,
            &fixture.session_id,
            &fixture.email,
            crate::app_context::FIXTURE_JWT_ISSUER,
            UserType::User,
            vec![Permission::User],
            vec!["user".to_owned()],
            RateLimitTier::User,
        ),
        edit,
    )
}

fn mint_claims(mut claims: JwtClaims, edit: impl FnOnce(&mut JwtClaims)) -> JwtToken {
    edit(&mut claims);
    let keys = test_signing_keys();
    let mut header = Header::new(keys.algorithm().jwt());
    header.kid = Some(keys.active_kid().to_owned());
    JwtToken::new(encode(&header, &claims, keys.encoding_key()).expect("encode jwt"))
}

#[allow(
    clippy::too_many_arguments,
    reason = "test JWT minter threads each claim explicitly"
)]
fn mint_jwt_internal(
    user_id: &UserId,
    session_id: &SessionId,
    email: &str,
    issuer: &str,
    user_type: UserType,
    scope: Vec<Permission>,
    roles: Vec<String>,
    rate_limit_tier: RateLimitTier,
) -> JwtToken {
    mint_claims(
        claims_for(
            user_id,
            session_id,
            email,
            issuer,
            user_type,
            scope,
            roles,
            rate_limit_tier,
        ),
        |_| {},
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "test JWT minter threads each claim explicitly"
)]
fn claims_for(
    user_id: &UserId,
    session_id: &SessionId,
    email: &str,
    issuer: &str,
    user_type: UserType,
    scope: Vec<Permission>,
    roles: Vec<String>,
    rate_limit_tier: RateLimitTier,
) -> JwtClaims {
    let now = Utc::now();
    let expiry = now + Duration::hours(1);
    JwtClaims {
        registered: RegisteredClaims {
            sub: user_id.to_string(),
            iat: now.timestamp(),
            exp: expiry.timestamp(),
            nbf: Some(now.timestamp()),
            iss: issuer.to_owned(),
            aud: JwtAudience::standard(),
            jti: Uuid::new_v4().to_string(),
        },
        custom: CustomClaims {
            scope,
            username: email.to_owned(),
            email: email.to_owned(),
            user_type,
            roles,
            attributes: BTreeMap::new(),
            client_id: None,
            token_type: TokenType::Bearer,
            auth_time: now.timestamp(),
            session_id: Some(session_id.clone()),
            rate_limit_tier: Some(rate_limit_tier),
            plugin_id: None,
            act: None,
            purpose: None,
            interaction: None,
            browser_session: false,
            ui_session: false,
        },
    }
}

pub async fn seed_admin_credential(pool: &DbPool, email_base: &str) -> Result<AuthedFixture> {
    let user_id = UserId::generate();
    let session_id = SessionId::generate();
    let email = unique_email(email_base, &user_id);
    seed_user_row_with_roles(
        pool,
        &user_id,
        &email,
        &["admin".to_owned(), "user".to_owned()],
    )
    .await?;
    seed_user_session(pool, &user_id, &session_id).await?;
    let jwt = mint_jwt_internal(
        &user_id,
        &session_id,
        &email,
        crate::app_context::FIXTURE_JWT_ISSUER,
        UserType::Admin,
        vec![Permission::Admin],
        vec!["admin".to_owned(), "user".to_owned()],
        RateLimitTier::Admin,
    );
    Ok(AuthedFixture {
        user_id,
        session_id,
        email,
        jwt,
    })
}

pub async fn seed_bridge_credential(pool: &DbPool, email_base: &str) -> Result<AuthedFixture> {
    let user_id = UserId::generate();
    let session_id = SessionId::generate();
    let email = unique_email(email_base, &user_id);
    seed_user_row(pool, &user_id, &email).await?;
    seed_user_session(pool, &user_id, &session_id).await?;
    let jwt = mint_jwt_internal(
        &user_id,
        &session_id,
        &email,
        crate::app_context::FIXTURE_JWT_ISSUER,
        UserType::User,
        vec![Permission::User],
        vec!["user".to_owned()],
        RateLimitTier::User,
    );
    Ok(AuthedFixture {
        user_id,
        session_id,
        email,
        jwt,
    })
}

/// The web session every visitor is given: an account whose one role is
/// `anonymous` and a token of the anonymous scope.
pub async fn seed_anonymous_credential(pool: &DbPool, email_base: &str) -> Result<AuthedFixture> {
    let user_id = UserId::generate();
    let session_id = SessionId::generate();
    let email = unique_email(email_base, &user_id);
    let roles = vec!["anonymous".to_owned()];
    seed_user_row_with_roles(pool, &user_id, &email, &roles).await?;
    seed_user_session(pool, &user_id, &session_id).await?;
    let jwt = mint_jwt_internal(
        &user_id,
        &session_id,
        &email,
        crate::app_context::FIXTURE_JWT_ISSUER,
        UserType::Anon,
        vec![Permission::Anonymous],
        roles,
        RateLimitTier::Anon,
    );
    Ok(AuthedFixture {
        user_id,
        session_id,
        email,
        jwt,
    })
}

/// A bridge device's own token, as the exchange-code flow issues it: the
/// bridge client, first-party audiences, an optional `purpose`.
pub async fn seed_bridge_client_credential(
    pool: &DbPool,
    email_base: &str,
    purpose: Option<&str>,
) -> Result<AuthedFixture> {
    let mut fixture = seed_bridge_credential(pool, email_base).await?;
    fixture.jwt = mint_edited(&fixture, |claims| {
        claims.custom.client_id = Some(systemprompt_identifiers::ClientId::bridge());
        claims.custom.purpose = purpose.map(str::to_owned);
    });
    Ok(fixture)
}

pub async fn seed_purpose_bound_session(
    pool: &DbPool,
    owner: &AuthedFixture,
    purpose: String,
) -> Result<JwtToken> {
    let session_id = SessionId::generate();
    seed_user_session(pool, &owner.user_id, &session_id).await?;
    let bound = AuthedFixture {
        user_id: owner.user_id.clone(),
        session_id,
        email: owner.email.clone(),
        jwt: owner.jwt.clone(),
    };
    Ok(mint_edited(&bound, |claims| {
        claims.custom.purpose = Some(purpose);
    }))
}

/// A bridge device's private device token, as a bridge exchange mints it
/// beside the host token: the bridge client, audience `bridge.device` alone.
pub async fn seed_bridge_device_credential(
    pool: &DbPool,
    email_base: &str,
) -> Result<AuthedFixture> {
    let mut fixture = seed_bridge_credential(pool, email_base).await?;
    fixture.jwt = mint_edited(&fixture, |claims| {
        claims.registered.aud = vec![JwtAudience::Resource(
            systemprompt_models::documents::BRIDGE_DEVICE_AUDIENCE.to_owned(),
        )];
        claims.custom.client_id = Some(systemprompt_identifiers::ClientId::bridge());
    });
    Ok(fixture)
}

/// A bridge device's Drive sync credential, as `POST /bridge/drive/token`
/// issues it: the bridge client, audience `bridge.drive_sync`, no purpose.
pub async fn seed_drive_credential(pool: &DbPool, email_base: &str) -> Result<AuthedFixture> {
    let mut fixture = seed_bridge_credential(pool, email_base).await?;
    fixture.jwt = mint_edited(&fixture, |claims| {
        claims.registered.aud = vec![JwtAudience::Resource(
            systemprompt_models::documents::DRIVE_SYNC_AUDIENCE.to_owned(),
        )];
        claims.custom.client_id = Some(systemprompt_identifiers::ClientId::bridge());
    });
    Ok(fixture)
}

/// A per-test admin and user, each with its own row, session and token, so
/// owner-scoped rows a test writes and reads are keyed to owners no other
/// test shares.
#[derive(Debug, Clone)]
pub struct FixtureOwners {
    pub admin: AuthedFixture,
    pub user: AuthedFixture,
}

pub async fn seed_fixture_owners(pool: &DbPool, label: &str) -> Result<FixtureOwners> {
    let admin = seed_admin_credential(pool, &format!("{label}-admin@fixture.invalid")).await?;
    let user = seed_bridge_credential(pool, &format!("{label}-user@fixture.invalid")).await?;
    Ok(FixtureOwners { admin, user })
}

fn unique_email(base: &str, user_id: &UserId) -> String {
    let (local, domain) = base.split_once('@').unwrap_or((base, "example.invalid"));
    format!("{local}+{}@{domain}", user_id.as_str())
}
