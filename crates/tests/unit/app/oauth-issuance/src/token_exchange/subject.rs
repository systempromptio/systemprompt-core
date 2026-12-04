//! Subject-token validation for RFC 8693 token exchange.
//!
//! `validate_subject_token` decides which verification path a subject token
//! takes and rejects everything it cannot verify. These tests cover the
//! rejection surface — unsupported token type, malformed token, unknown or
//! untrusted issuer, missing `kid`, wrong algorithm — and the self-issued
//! happy path, which is the one path that needs no network.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use systemprompt_identifiers::{AccessTokenId, SessionId, UserId};
use systemprompt_manifest::profile::TrustedIssuer;
use systemprompt_models::auth::{
    AuthenticatedUser, Permission, TokenAuthority, TokenInteraction, UserJwtRequest,
};
use systemprompt_oauth_issuance::surface::IdentityConfigView;
use systemprompt_oauth_issuance::token_exchange::subject::{
    jwks_host_allowlist, validate_subject_token,
};
use systemprompt_oauth_issuance::{IssuanceError, JwksCache};
use systemprompt_security::DeploymentTokenAuthority;
use systemprompt_test_fixtures::{fixture_config, mint_admin_jwt};

const ACCESS_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:access_token";
const ID_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:id_token";
const JWT_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:jwt";

fn config() -> IdentityConfigView {
    IdentityConfigView::of(&fixture_config("postgres://unused/unused"))
}

fn unsigned_jwt(header: &str, payload: &str) -> String {
    format!(
        "{}.{}.c2ln",
        URL_SAFE_NO_PAD.encode(header),
        URL_SAFE_NO_PAD.encode(payload)
    )
}

fn err(result: Result<impl Sized, IssuanceError>) -> String {
    result
        .map(|_| ())
        .expect_err("expected rejection")
        .to_string()
}

#[tokio::test]
async fn rejects_unsupported_subject_token_type() {
    let token = unsigned_jwt(
        r#"{"alg":"RS256","kid":"k1"}"#,
        r#"{"iss":"https://x.test"}"#,
    );

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        "urn:ietf:params:oauth:token-type:refresh_token",
        &config(),
        &JwksCache::new(),
    )
    .await);

    assert!(message.contains("subject_token_type"), "{message}");
}

#[tokio::test]
async fn accepts_the_three_declared_subject_token_types() {
    let token = unsigned_jwt(
        r#"{"alg":"RS256","kid":"k1"}"#,
        r#"{"iss":"https://x.test"}"#,
    );
    let config = config();

    for token_type in [ACCESS_TOKEN_TYPE, ID_TOKEN_TYPE, JWT_TOKEN_TYPE] {
        let message = err(validate_subject_token(
            &systemprompt_test_fixtures::test_signing_keys(),
            &token,
            token_type,
            &config,
            &JwksCache::new(),
        )
        .await);
        assert!(
            !message.contains("subject_token_type"),
            "{token_type} must pass the type check and fail later: {message}"
        );
    }
}

#[tokio::test]
async fn rejects_a_malformed_jwt_header() {
    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        "not-a-jwt",
        ACCESS_TOKEN_TYPE,
        &config(),
        &JwksCache::new(),
    )
    .await);

    assert!(message.contains("malformed JWT header"), "{message}");
}

#[tokio::test]
async fn rejects_an_untrusted_issuer() {
    let token = unsigned_jwt(
        r#"{"alg":"RS256","kid":"k1"}"#,
        r#"{"iss":"https://attacker.test"}"#,
    );

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        ACCESS_TOKEN_TYPE,
        &config(),
        &JwksCache::new(),
    )
    .await);

    assert!(
        message.contains("is not trusted") && message.contains("https://attacker.test"),
        "{message}"
    );
}

#[tokio::test]
async fn rejects_a_trusted_issuer_token_with_no_kid() {
    let mut config = config();
    config.trusted_issuers = vec![TrustedIssuer {
        issuer: "https://idp.test".to_owned(),
        jwks_uri: "https://idp.test/jwks".to_owned(),
        audience: "systemprompt".to_owned(),
        typ_allowlist: vec![],
        allowed_client_ids: vec![],
        can_issue_id_jag: false,
        link: Default::default(),
    }];
    let token = unsigned_jwt(r#"{"alg":"RS256"}"#, r#"{"iss":"https://idp.test"}"#);

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        ACCESS_TOKEN_TYPE,
        &config,
        &JwksCache::new(),
    )
    .await);

    assert!(message.contains("must carry a kid header"), "{message}");
}

#[tokio::test]
async fn rejects_a_self_issued_token_whose_algorithm_is_not_its_keys() {
    let config = config();
    let keys = systemprompt_test_fixtures::test_signing_keys();
    let token = unsigned_jwt(
        &format!(r#"{{"alg":"HS256","kid":"{}"}}"#, keys.active_kid()),
        &format!(r#"{{"iss":"{}"}}"#, config.jwt_issuer),
    );

    let message =
        err(
            validate_subject_token(&keys, &token, ACCESS_TOKEN_TYPE, &config, &JwksCache::new())
                .await,
        );

    assert!(message.contains("must be signed with RS256"), "{message}");
}

#[tokio::test]
async fn rejects_a_self_issued_token_with_an_unknown_kid() {
    let config = config();
    let token = unsigned_jwt(
        r#"{"alg":"RS256","kid":"no-such-key"}"#,
        &format!(r#"{{"iss":"{}"}}"#, config.jwt_issuer),
    );

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        ACCESS_TOKEN_TYPE,
        &config,
        &JwksCache::new(),
    )
    .await);

    assert!(message.contains("no-such-key"), "{message}");
}

#[tokio::test]
async fn accepts_a_self_issued_token_and_returns_its_scope() {
    let config = config();
    let user = UserId::new("00000000-0000-4000-8000-0000000007e5");
    let token = mint_admin_jwt(&user, "subject@exchange.invalid", &config.jwt_issuer);

    let identity = validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        token.as_str(),
        ACCESS_TOKEN_TYPE,
        &config,
        &JwksCache::new(),
    )
    .await
    .expect("a token this issuer signed must validate");

    assert!(
        !identity.scope.is_empty(),
        "an admin token carries its permissions through the exchange"
    );
    assert!(
        identity.prior_act.is_none(),
        "a directly-issued token has no prior delegation chain"
    );
}

fn minted_with(config: &IdentityConfigView, interaction: Option<TokenInteraction>) -> String {
    let authority = DeploymentTokenAuthority::new(
        systemprompt_test_fixtures::test_signing_keys(),
        &config.jwt_issuer,
    );
    let user = AuthenticatedUser::new(
        UserId::new("00000000-0000-4000-8000-0000000007e6"),
        "subject".to_owned(),
        "subject@exchange.invalid".to_owned(),
        vec![Permission::User],
    );
    authority
        .mint_user_jwt(&UserJwtRequest {
            permissions: vec![Permission::User],
            user,
            session_id: SessionId::generate(),
            jti: AccessTokenId::generate(),
            audience: config.jwt_audiences.clone(),
            ttl: chrono::Duration::hours(1),
            client_id: None,
            purpose: None,
            plugin_id: None,
            interaction,
            browser_session: false,
            ui_session: false,
            auth_time: None,
        })
        .expect("mint subject")
}

#[tokio::test]
async fn the_subject_interaction_claim_carries_through_and_is_never_invented() {
    let config = config();
    for interaction in [
        None,
        Some(TokenInteraction::NonInteractive),
        Some(TokenInteraction::Interactive),
    ] {
        let identity = validate_subject_token(
            &systemprompt_test_fixtures::test_signing_keys(),
            &minted_with(&config, interaction),
            ACCESS_TOKEN_TYPE,
            &config,
            &JwksCache::new(),
        )
        .await
        .expect("a token this issuer signed must validate");
        assert_eq!(identity.interaction, interaction);
    }
}

fn trusted(jwks_uri: &str) -> TrustedIssuer {
    TrustedIssuer {
        issuer: "https://idp.test".to_owned(),
        jwks_uri: jwks_uri.to_owned(),
        audience: "systemprompt".to_owned(),
        typ_allowlist: vec![],
        allowed_client_ids: vec![],
        can_issue_id_jag: false,
        link: Default::default(),
    }
}

#[tokio::test]
async fn rejects_a_subject_token_whose_payload_is_not_base64url() {
    let token = format!(
        "{}.@@not-base64@@.c2ln",
        URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","kid":"k1"}"#)
    );

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        ACCESS_TOKEN_TYPE,
        &config(),
        &JwksCache::new(),
    )
    .await);

    assert!(message.contains("not base64url"), "{message}");
}

#[tokio::test]
async fn rejects_a_subject_token_whose_payload_carries_no_issuer() {
    let token = unsigned_jwt(r#"{"alg":"RS256","kid":"k1"}"#, r#"{"sub":"nobody"}"#);

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        ACCESS_TOKEN_TYPE,
        &config(),
        &JwksCache::new(),
    )
    .await);

    assert!(message.contains("missing iss"), "{message}");
}

#[tokio::test]
async fn rejects_a_trusted_issuer_token_whose_jwks_cannot_be_resolved() {
    let mut config = config();
    config.trusted_issuers = vec![trusted("http://127.0.0.1:1/jwks")];
    let token = unsigned_jwt(
        r#"{"alg":"RS256","kid":"k1"}"#,
        r#"{"iss":"https://idp.test"}"#,
    );

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        ACCESS_TOKEN_TYPE,
        &config,
        &JwksCache::new(),
    )
    .await);

    assert!(message.contains("JWKS resolution failed"), "{message}");
}

#[test]
fn the_jwks_host_allowlist_is_the_set_of_configured_jwks_hosts() {
    let hosts = jwks_host_allowlist(&[
        trusted("https://keys.idp.test/jwks.json"),
        trusted("https://other.idp.test:8443/jwks"),
    ]);

    assert_eq!(hosts, vec!["keys.idp.test", "other.idp.test"]);
}

#[test]
fn an_unparseable_jwks_uri_contributes_no_allowlist_host() {
    let hosts = jwks_host_allowlist(&[trusted("not a url"), trusted("https://good.idp.test/jwks")]);

    assert_eq!(
        hosts,
        vec!["good.idp.test"],
        "a malformed jwks_uri must not widen the allowlist"
    );
}

// Why: the outer `validate_subject_token` only demands a `kid` on the
// trusted-issuer branch, so a self-issued token without one reaches the
// self-issued verifier still carrying no key hint. It must be refused there
// rather than falling through to a key lookup with nothing to look up.
#[tokio::test]
async fn rejects_a_self_issued_token_with_no_kid() {
    let config = config();
    let token = unsigned_jwt(
        r#"{"alg":"RS256"}"#,
        &format!(r#"{{"iss":"{}"}}"#, config.jwt_issuer),
    );

    let message = err(validate_subject_token(
        &systemprompt_test_fixtures::test_signing_keys(),
        &token,
        ACCESS_TOKEN_TYPE,
        &config,
        &JwksCache::new(),
    )
    .await);

    assert!(
        message.contains("missing `kid` header"),
        "a self-issued token with no kid names no signing key; got: {message}"
    );
}
