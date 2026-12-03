//! ID-JAG subject validation for token exchange.
//!
//! An ID-JAG is single-use: `validate_id_jag_subject` verifies the signature
//! and JOSE `typ`, applies the claim policy, and burns the `jti` so a replay is
//! refused. These tests cover the header rejections, the replay burn, and the
//! scope the identity carries out.

use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use rsa::pkcs1::EncodeRsaPrivateKey;
use systemprompt_database::DbPool;
use systemprompt_identifiers::ClientId;
use systemprompt_oauth::services::validation::id_jag::ID_JAG_TYP;
use systemprompt_oauth_issuance::surface::IdentityConfigView;
use systemprompt_oauth_issuance::token_exchange::id_jag_subject::{
    IdJagContext, validate_id_jag_subject,
};
use systemprompt_oauth_issuance::{IssuanceError, JwksCache};
use systemprompt_test_fixtures::{
    fixture_config, test_database_url, test_db_pool, test_signing_keys,
};
use uuid::Uuid;

const CLIENT: &str = "sp_web";
const UPSTREAM: &str = systemprompt_test_fixtures::FIXTURE_UPSTREAM_ISSUER;

fn config() -> IdentityConfigView {
    IdentityConfigView::of(&fixture_config(&test_database_url()))
}

fn sign_id_jag(
    config: &IdentityConfigView,
    typ: Option<&str>,
    alg: Algorithm,
    claims: serde_json::Value,
) -> String {
    let keys = test_signing_keys();
    let key = keys.signing_key();
    let mut header = Header::new(alg);
    header.kid = Some(key.kid().to_owned());
    header.typ = typ.map(ToOwned::to_owned);
    let der = key.private_key().to_pkcs1_der().expect("der");
    let _ = config;
    encode(&header, &claims, &EncodingKey::from_rsa_der(der.as_bytes())).expect("sign")
}

fn claims(config: &IdentityConfigView, jti: &str, scope: &str) -> serde_json::Value {
    let now = Utc::now().timestamp();
    serde_json::json!({
        "iss": config.jwt_issuer,
        "sub": "user-id-jag",
        "aud": config.jwt_issuer,
        "client_id": CLIENT,
        "jti": jti,
        "iat": now,
        "exp": now + 300,
        "scope": scope,
        "upstream_iss": UPSTREAM,
    })
}

async fn validate(
    token: &str,
    pool: &DbPool,
    config: &IdentityConfigView,
) -> Result<Vec<String>, IssuanceError> {
    let repo = systemprompt_test_fixtures::oauth_fixture_repository(pool);
    let keys = test_signing_keys();
    validate_id_jag_subject(
        token,
        &ClientId::new(CLIENT),
        IdJagContext {
            repo: &repo,
            keys: &keys,
            global: config,
            jwks: &JwksCache::new(),
        },
    )
    .await
    .map(|identity| {
        identity
            .scope
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    })
}

#[tokio::test]
async fn rejects_a_token_without_the_id_jag_typ() {
    let config = config();
    let pool = test_db_pool().await;
    let token = sign_id_jag(
        &config,
        Some("JWT"),
        Algorithm::RS256,
        claims(&config, &Uuid::new_v4().to_string(), "admin"),
    );

    let err = validate(&token, &pool, &config)
        .await
        .expect_err("a plain JWT typ must not pass as an ID-JAG");

    assert!(err.to_string().contains("typ"), "{err}");
}

#[tokio::test]
async fn rejects_a_token_that_is_not_rs256() {
    let config = config();
    let pool = test_db_pool().await;
    let keys = test_signing_keys();
    let key = keys.signing_key();
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some(key.kid().to_owned());
    header.typ = Some(ID_JAG_TYP.to_owned());
    let token = encode(
        &header,
        &claims(&config, &Uuid::new_v4().to_string(), "admin"),
        &EncodingKey::from_secret(b"not-the-authority").expect("hmac key"),
    )
    .expect("sign");

    let err = validate(&token, &pool, &config)
        .await
        .expect_err("HS256 must be refused");

    assert!(err.to_string().contains("RS256"), "{err}");
}

#[tokio::test]
async fn rejects_an_issuer_that_is_not_trusted() {
    let mut config = config();
    let pool = test_db_pool().await;
    let mut body = claims(&config, &Uuid::new_v4().to_string(), "admin");
    body["iss"] = serde_json::json!("https://attacker.test");
    let token = sign_id_jag(&config, Some(ID_JAG_TYP), Algorithm::RS256, body);
    config.trusted_issuers.clear();

    let err = validate(&token, &pool, &config)
        .await
        .expect_err("an unknown issuer has no key to verify against");

    assert!(err.to_string().contains("is not trusted"), "{err}");
}

#[tokio::test]
async fn accepts_a_self_issued_id_jag_and_carries_its_scope() {
    let config = config();
    let pool = test_db_pool().await;
    let token = sign_id_jag(
        &config,
        Some(ID_JAG_TYP),
        Algorithm::RS256,
        claims(&config, &Uuid::new_v4().to_string(), "admin"),
    );

    let scope = validate(&token, &pool, &config)
        .await
        .expect("a well-formed self-issued ID-JAG validates");

    assert!(!scope.is_empty(), "the granted scope reaches the caller");
}

#[tokio::test]
async fn refuses_the_same_id_jag_twice() {
    let config = config();
    let pool = test_db_pool().await;
    let token = sign_id_jag(
        &config,
        Some(ID_JAG_TYP),
        Algorithm::RS256,
        claims(&config, &Uuid::new_v4().to_string(), "admin"),
    );

    validate(&token, &pool, &config)
        .await
        .expect("first use succeeds");
    let err = validate(&token, &pool, &config)
        .await
        .expect_err("an ID-JAG is single-use");

    assert!(err.to_string().contains("replay"), "{err}");
}

fn unsigned(header: &str, payload: &str) -> String {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    format!(
        "{}.{}.c2ln",
        URL_SAFE_NO_PAD.encode(header),
        URL_SAFE_NO_PAD.encode(payload)
    )
}

async fn reject(token: &str, config: &IdentityConfigView) -> String {
    let pool = test_db_pool().await;
    validate(token, &pool, config)
        .await
        .expect_err("this ID-JAG must be refused")
        .to_string()
}

#[tokio::test]
async fn a_subject_that_is_not_a_jwt_is_refused_before_any_lookup() {
    let message = reject("not-a-jwt-at-all", &config()).await;

    assert!(message.contains("header decode failed"), "{message}");
}

#[tokio::test]
async fn an_id_jag_without_a_kid_cannot_be_verified() {
    let config = config();
    let token = unsigned(
        &format!(r#"{{"alg":"RS256","typ":"{ID_JAG_TYP}"}}"#),
        &format!(r#"{{"iss":"{}"}}"#, config.jwt_issuer),
    );

    let message = reject(&token, &config).await;

    assert!(message.contains("missing `kid`"), "{message}");
}

#[tokio::test]
async fn a_self_issued_id_jag_naming_an_unknown_kid_is_refused() {
    let config = config();
    let token = unsigned(
        &format!(r#"{{"alg":"RS256","typ":"{ID_JAG_TYP}","kid":"retired-key"}}"#),
        &format!(r#"{{"iss":"{}"}}"#, config.jwt_issuer),
    );

    let message = reject(&token, &config).await;

    assert!(message.contains("retired-key"), "{message}");
}

#[tokio::test]
async fn a_trusted_issuer_id_jag_whose_jwks_is_unreachable_is_refused() {
    let mut config = config();
    config.trusted_issuers = vec![systemprompt_manifest::profile::TrustedIssuer {
        issuer: "https://idp.test".to_owned(),
        jwks_uri: "http://127.0.0.1:1/jwks".to_owned(),
        audience: config.jwt_issuer.clone(),
        typ_allowlist: vec![],
        allowed_client_ids: vec![systemprompt_identifiers::ClientId::new(CLIENT)],
        can_issue_id_jag: true,
        link: Default::default(),
    }];
    let token = unsigned(
        &format!(r#"{{"alg":"RS256","typ":"{ID_JAG_TYP}","kid":"k1"}}"#),
        r#"{"iss":"https://idp.test"}"#,
    );

    let message = reject(&token, &config).await;

    // An unverifiable signature must never fall through to the claim policy:
    // the failure has to be the JWKS resolution itself.
    assert!(message.contains("JWKS resolution failed"), "{message}");
}
#[tokio::test]
async fn a_signed_id_jag_with_an_unrepresentable_expiry_is_rejected_without_burning_its_jti() {
    let config = config();
    let pool = test_db_pool().await;
    let jti = Uuid::new_v4().to_string();
    let mut body = claims(&config, &jti, "admin");
    body["exp"] = serde_json::json!(i64::MAX);
    let token = sign_id_jag(&config, Some(ID_JAG_TYP), Algorithm::RS256, body);

    let first = validate(&token, &pool, &config)
        .await
        .expect_err("an expiry outside chrono's timestamp range must fail closed");
    assert!(first.to_string().contains("exp is out of range"), "{first}");
    let second = validate(&token, &pool, &config)
        .await
        .expect_err("invalid expiry must fail consistently rather than consume replay state");
    assert!(
        second.to_string().contains("exp is out of range"),
        "{second}"
    );
    let replay_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM id_jag_replay WHERE jti = $1")
        .bind(&jti)
        .fetch_one(pool.pool().as_ref())
        .await
        .expect("read ID-JAG replay state");
    assert_eq!(
        replay_rows, 0,
        "invalid expiry must not consume replay state"
    );
}
