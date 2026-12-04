use chrono::{Duration, Utc};
use http::HeaderMap;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use systemprompt_identifiers::{ClientId, SessionId};
use systemprompt_models::auth::{
    CustomClaims, JwtAudience, JwtClaims, Permission, RateLimitTier, RegisteredClaims, TokenType,
    UserType,
};
use systemprompt_security::jwt::encode_first_party;
use systemprompt_security::keys::SigningKeys;
use systemprompt_security::{AuthError, AuthValidationService};

fn sample_claims(iss: &str) -> JwtClaims {
    let now = Utc::now();
    JwtClaims {
        registered: RegisteredClaims {
            sub: "user-1".to_string(),
            iat: now.timestamp(),
            exp: (now + Duration::hours(1)).timestamp(),
            nbf: Some(now.timestamp()),
            iss: iss.to_string(),
            aud: vec![JwtAudience::Api],
            jti: "jti-1".to_string(),
        },
        custom: CustomClaims {
            scope: vec![Permission::User],
            username: "u".to_string(),
            email: "u@example.com".to_string(),
            user_type: UserType::User,
            roles: vec!["user".to_string()],
            attributes: std::collections::BTreeMap::new(),
            client_id: Some(ClientId::new("c")),
            token_type: TokenType::Bearer,
            auth_time: now.timestamp(),
            session_id: Some(SessionId::new("s")),
            rate_limit_tier: Some(RateLimitTier::User),
            plugin_id: None,
            act: None,
            purpose: None,
            interaction: None,
            browser_session: false,
            ui_session: false,
        },
    }
}

fn auth_header(token: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(
        "authorization",
        format!("Bearer {token}").parse().expect("hv"),
    );
    h
}

#[tokio::test]
async fn hs256_token_is_rejected_with_unsupported_algorithm_error() {
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some(
        systemprompt_test_fixtures::test_signing_keys()
            .active_kid()
            .to_string(),
    );
    let token = encode(
        &header,
        &sample_claims("integration-issuer"),
        &EncodingKey::from_secret(b"shared-secret-not-rs256").expect("hmac key"),
    )
    .expect("encode hs256");

    let svc = AuthValidationService::new(
        "integration-issuer".to_string(),
        vec![JwtAudience::Api],
        systemprompt_test_fixtures::test_signing_keys()
            .keyring()
            .clone(),
    );
    let err = svc
        .validate_request(&auth_header(&token))
        .expect_err("hs256 must be rejected");
    assert!(
        matches!(err, AuthError::UnsupportedAlgorithm { .. }),
        "expected UnsupportedAlgorithm, got {err:?}",
    );
}

#[tokio::test]
async fn rs256_token_without_kid_is_rejected_with_missing_kid_error() {
    let key = systemprompt_test_fixtures::next_test_key();
    let enc = key.encoding_key().expect("encoding key");
    let header = Header::new(Algorithm::RS256);
    let token = encode(&header, &sample_claims("integration-issuer"), &enc).expect("rs256 encode");

    let svc = AuthValidationService::new(
        "integration-issuer".to_string(),
        vec![JwtAudience::Api],
        systemprompt_test_fixtures::test_signing_keys()
            .keyring()
            .clone(),
    );
    let err = svc
        .validate_request(&auth_header(&token))
        .expect_err("missing kid must be rejected");
    assert!(
        matches!(err, AuthError::MissingKid),
        "expected MissingKid, got {err:?}",
    );
}

#[tokio::test]
async fn rs256_token_with_unknown_kid_is_rejected_with_unknown_kid_error() {
    let foreign = systemprompt_test_fixtures::next_test_key();
    let enc = foreign.encoding_key().expect("encoding key");
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(foreign.kid().to_string());
    let token = encode(&header, &sample_claims("integration-issuer"), &enc).expect("rs256 encode");

    let svc = AuthValidationService::new(
        "integration-issuer".to_string(),
        vec![JwtAudience::Api],
        systemprompt_test_fixtures::test_signing_keys()
            .keyring()
            .clone(),
    );
    let err = svc
        .validate_request(&auth_header(&token))
        .expect_err("foreign kid must be rejected");
    assert!(
        matches!(err, AuthError::UnknownKid(ref k) if k == foreign.kid()),
        "expected UnknownKid({}), got {err:?}",
        foreign.kid(),
    );
}

fn service_over(keys: &SigningKeys) -> AuthValidationService {
    AuthValidationService::new(
        "integration-issuer".to_string(),
        vec![JwtAudience::Api],
        keys.keyring().clone(),
    )
}

fn forged(alg: Algorithm, kid: &str, key: &EncodingKey) -> String {
    let mut header = Header::new(alg);
    header.kid = Some(kid.to_string());
    encode(&header, &sample_claims("integration-issuer"), key).expect("encode")
}

#[tokio::test]
async fn eddsa_token_from_an_ed25519_deployment_is_accepted() {
    let keys = systemprompt_test_fixtures::test_ed25519_signing_keys();
    let token = encode_first_party(&keys, &sample_claims("integration-issuer")).expect("sign");
    service_over(&keys)
        .validate_request(&auth_header(&token))
        .expect("an EdDSA token signed by the active Ed25519 key verifies");
}

#[tokio::test]
async fn eddsa_token_naming_an_rsa_kid_is_rejected_with_unsupported_algorithm_error() {
    let keys = systemprompt_test_fixtures::test_signing_keys();
    let attacker = systemprompt_test_fixtures::ed25519_test_key();
    let token = forged(
        Algorithm::EdDSA,
        keys.active_kid(),
        &attacker.encoding_key().expect("encoding key"),
    );
    let err = service_over(&keys)
        .validate_request(&auth_header(&token))
        .expect_err("EdDSA must not verify against an RSA kid");
    assert!(
        matches!(err, AuthError::UnsupportedAlgorithm { ref expected, .. } if expected == "RS256"),
        "expected UnsupportedAlgorithm, got {err:?}",
    );
}

#[tokio::test]
async fn rs256_token_naming_an_ed25519_kid_is_rejected_with_unsupported_algorithm_error() {
    let keys = systemprompt_test_fixtures::test_ed25519_signing_keys();
    let attacker = systemprompt_test_fixtures::next_test_key();
    let token = forged(
        Algorithm::RS256,
        keys.active_kid(),
        &attacker.encoding_key().expect("encoding key"),
    );
    let err = service_over(&keys)
        .validate_request(&auth_header(&token))
        .expect_err("RS256 must not verify against an Ed25519 kid");
    assert!(
        matches!(err, AuthError::UnsupportedAlgorithm { ref expected, .. } if expected == "EdDSA"),
        "expected UnsupportedAlgorithm, got {err:?}",
    );
}

#[tokio::test]
async fn hs256_keyed_with_the_ed25519_public_key_is_rejected_with_unsupported_algorithm_error() {
    let keys = systemprompt_test_fixtures::test_ed25519_signing_keys();
    let public_pem = keys.signing_key().public_key_pem().expect("public pem");
    let token = forged(
        Algorithm::HS256,
        keys.active_kid(),
        &EncodingKey::from_secret(public_pem.as_bytes()).expect("hmac key"),
    );
    let err = service_over(&keys)
        .validate_request(&auth_header(&token))
        .expect_err("HS256 keyed with the public key must be rejected");
    assert!(
        matches!(err, AuthError::UnsupportedAlgorithm { .. }),
        "expected UnsupportedAlgorithm, got {err:?}",
    );
}

#[tokio::test]
async fn eddsa_token_with_unknown_kid_is_rejected_with_unknown_kid_error() {
    let keys = systemprompt_test_fixtures::test_ed25519_signing_keys();
    let foreign = systemprompt_test_fixtures::ed25519_test_key();
    let token = forged(
        Algorithm::EdDSA,
        foreign.kid(),
        &foreign.encoding_key().expect("encoding key"),
    );
    let err = service_over(&keys)
        .validate_request(&auth_header(&token))
        .expect_err("a foreign Ed25519 kid must be rejected");
    assert!(
        matches!(err, AuthError::UnknownKid(ref k) if k == foreign.kid()),
        "expected UnknownKid, got {err:?}",
    );
}
