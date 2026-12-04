//! The first-party token algorithm follows the key that signed it.
//!
//! An RSA key signs RS256 and an Ed25519 key signs `EdDSA`; each verifies only
//! tokens whose header names its own algorithm. The header never selects the
//! key or the algorithm: a token naming another algorithm for a known `kid`,
//! `none`, or HMAC keyed with the public key is refused, and an unknown `kid`
//! is refused before any algorithm is considered.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{Duration, Utc};
use jsonwebtoken::{Algorithm, EncodingKey, Header, decode_header, encode};
use systemprompt_identifiers::{ClientId, ServiceName, SessionId};
use systemprompt_models::auth::{
    CustomClaims, JwtAudience, JwtClaims, Permission, RateLimitTier, RegisteredClaims, TokenType,
    UserType,
};
use systemprompt_security::AuthError;
use systemprompt_security::jwt::{
    ValidationPolicy, decode_first_party_claims, encode_first_party, mint_owner_hop,
    verify_owner_hop,
};
use systemprompt_security::keys::{
    SigningAlgorithm, SigningKeys, TokenSigningKey, TokenVerificationKeys, VerificationKeyring,
};
use systemprompt_test_fixtures::{ed25519_test_key, test_ed25519_signing_keys, test_signing_keys};

const ISSUER: &str = "https://issuer.test";

fn sample_claims() -> JwtClaims {
    let now = Utc::now();
    JwtClaims {
        registered: RegisteredClaims {
            sub: "user-1".to_owned(),
            iat: now.timestamp(),
            exp: (now + Duration::hours(1)).timestamp(),
            nbf: Some(now.timestamp()),
            iss: ISSUER.to_owned(),
            aud: vec![JwtAudience::Api],
            jti: "jti-alg".to_owned(),
        },
        custom: CustomClaims {
            scope: vec![Permission::User],
            username: "u".to_owned(),
            email: "u@example.com".to_owned(),
            user_type: UserType::User,
            roles: vec!["user".to_owned()],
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

fn verify(keyring: &VerificationKeyring, token: &str) -> Result<JwtClaims, AuthError> {
    decode_first_party_claims(keyring, token, &ValidationPolicy::session_context(ISSUER))
}

fn forge(alg: Algorithm, kid: &str, key: &EncodingKey) -> String {
    let mut header = Header::new(alg);
    header.kid = Some(kid.to_owned());
    encode(&header, &sample_claims(), key).expect("encode forged token")
}

fn assert_algorithm_refused(err: &AuthError, got: &str, expected: &str) {
    assert!(
        matches!(err, AuthError::UnsupportedAlgorithm { got: g, expected: e } if g == got && e == expected),
        "expected UnsupportedAlgorithm({got} for a {expected} key), got {err:?}"
    );
}

#[test]
fn an_rsa_key_signs_rs256_and_its_token_verifies() {
    let keys = test_signing_keys();
    assert_eq!(keys.algorithm(), SigningAlgorithm::Rs256);
    let token = encode_first_party(&keys, &sample_claims()).expect("sign");

    let header = decode_header(&token).expect("header");
    assert_eq!(header.alg, Algorithm::RS256);
    assert_eq!(header.kid.as_deref(), Some(keys.active_kid()));
    let claims = verify(keys.keyring(), &token).expect("RS256 token verifies");
    assert_eq!(claims.registered.jti, "jti-alg");
}

#[test]
fn an_ed25519_key_signs_eddsa_and_its_token_verifies() {
    let keys = test_ed25519_signing_keys();
    assert_eq!(keys.algorithm(), SigningAlgorithm::EdDsa);
    let token = encode_first_party(&keys, &sample_claims()).expect("sign");

    let header = decode_header(&token).expect("header");
    assert_eq!(header.alg, Algorithm::EdDSA);
    assert_eq!(header.kid.as_deref(), Some(keys.active_kid()));
    let claims = verify(keys.keyring(), &token).expect("EdDSA token verifies");
    assert_eq!(claims.registered.jti, "jti-alg");
}

#[test]
fn an_eddsa_header_on_an_rsa_kid_is_refused() {
    let keys = test_signing_keys();
    let attacker = ed25519_test_key();
    let token = forge(
        Algorithm::EdDSA,
        keys.active_kid(),
        &attacker.encoding_key().expect("encoding key"),
    );
    let err = verify(keys.keyring(), &token).expect_err("EdDSA on an RSA kid accepted");
    assert_algorithm_refused(&err, "EdDSA", "RS256");
}

#[test]
fn an_rs256_header_on_an_ed25519_kid_is_refused() {
    let keys = test_ed25519_signing_keys();
    let attacker = systemprompt_test_fixtures::next_test_key();
    let token = forge(
        Algorithm::RS256,
        keys.active_kid(),
        &attacker.encoding_key().expect("encoding key"),
    );
    let err = verify(keys.keyring(), &token).expect_err("RS256 on an Ed25519 kid accepted");
    assert_algorithm_refused(&err, "RS256", "EdDSA");
}

#[test]
fn hs256_keyed_with_the_published_public_key_is_refused_for_both_key_types() {
    for keys in [test_signing_keys(), test_ed25519_signing_keys()] {
        let public_pem = keys.signing_key().public_key_pem().expect("public pem");
        let token = forge(
            Algorithm::HS256,
            keys.active_kid(),
            &EncodingKey::from_secret(public_pem.as_bytes()).expect("hmac key"),
        );
        let err = verify(keys.keyring(), &token).expect_err("HS256 confusion accepted");
        assert_algorithm_refused(&err, "HS256", keys.algorithm().as_str());
    }
}

#[test]
fn an_unsigned_none_token_is_refused() {
    let keys = test_ed25519_signing_keys();
    let header = format!(r#"{{"alg":"none","kid":"{}"}}"#, keys.active_kid());
    let payload = serde_json::to_vec(&sample_claims()).expect("claims json");
    let token = format!(
        "{}.{}.",
        URL_SAFE_NO_PAD.encode(header),
        URL_SAFE_NO_PAD.encode(payload)
    );
    let err = verify(keys.keyring(), &token).expect_err("alg none accepted");
    assert!(matches!(err, AuthError::InvalidToken(_)), "{err:?}");
}

#[test]
fn an_unknown_kid_is_refused_for_either_algorithm() {
    for (keys, foreign) in [
        (
            test_signing_keys(),
            systemprompt_test_fixtures::next_test_key(),
        ),
        (test_ed25519_signing_keys(), ed25519_test_key()),
    ] {
        let token = forge(
            foreign.algorithm().jwt(),
            foreign.kid(),
            &foreign.encoding_key().expect("encoding key"),
        );
        let err = verify(keys.keyring(), &token).expect_err("unknown kid accepted");
        assert!(
            matches!(&err, AuthError::UnknownKid { kid } if kid == foreign.kid()),
            "{err:?}"
        );
    }
}

#[test]
fn a_keyring_binds_each_kid_to_its_own_algorithm() {
    let rsa = systemprompt_test_fixtures::next_test_key();
    let ed25519 = ed25519_test_key();
    let ring = VerificationKeyring::new(TokenVerificationKeys {
        active: rsa.jwk(),
        staged: Some(ed25519.jwk()),
        retired: Vec::new(),
    })
    .expect("ring");
    assert_eq!(
        ring.key_for_kid(rsa.kid()).map(|(_, alg)| alg),
        Some(SigningAlgorithm::Rs256)
    );
    assert_eq!(
        ring.key_for_kid(ed25519.kid()).map(|(_, alg)| alg),
        Some(SigningAlgorithm::EdDsa)
    );
    assert_eq!(
        ring.signing_algorithms(),
        [SigningAlgorithm::Rs256, SigningAlgorithm::EdDsa]
    );
}

#[test]
fn a_keyring_of_one_key_type_advertises_one_algorithm() {
    assert_eq!(
        test_ed25519_signing_keys().keyring().signing_algorithms(),
        [SigningAlgorithm::EdDsa]
    );
    assert_eq!(
        test_signing_keys().keyring().signing_algorithms(),
        [SigningAlgorithm::Rs256]
    );
}

#[test]
fn a_published_jwk_whose_algorithm_disagrees_with_its_key_type_is_refused() {
    let mut jwk = ed25519_test_key().jwk();
    jwk.alg = "RS256".to_owned();
    let active = systemprompt_test_fixtures::next_test_key().jwk();
    let err = VerificationKeyring::new(TokenVerificationKeys {
        active,
        staged: Some(jwk),
        retired: Vec::new(),
    })
    .expect_err("a mislabelled key must not enter the keyring");
    assert!(
        matches!(
            err,
            systemprompt_security::keys::KeyError::JwkAlgorithmMismatch { .. }
        ),
        "{err:?}"
    );
}

#[test]
fn a_typed_hop_token_follows_the_key_algorithm_too() {
    let service = ServiceName::new("alg-service");
    let keys: SigningKeys = test_ed25519_signing_keys();
    let token = mint_owner_hop(&keys, ISSUER, &service).expect("mint");
    assert_eq!(decode_header(&token).expect("header").alg, Algorithm::EdDSA);
    verify_owner_hop(keys.keyring(), ISSUER, &service, &token).expect("EdDSA hop verifies");

    let rsa_keys = test_signing_keys();
    let err = verify_owner_hop(rsa_keys.keyring(), ISSUER, &service, &token)
        .expect_err("a hop from another key verifies");
    assert!(matches!(err, AuthError::UnknownKid { .. }), "{err:?}");
}

#[test]
fn a_token_signing_key_reports_its_algorithm() {
    let rsa: TokenSigningKey = systemprompt_test_fixtures::next_test_key();
    assert_eq!(rsa.algorithm().jwt(), Algorithm::RS256);
    assert_eq!(ed25519_test_key().algorithm().jwt(), Algorithm::EdDSA);
}
