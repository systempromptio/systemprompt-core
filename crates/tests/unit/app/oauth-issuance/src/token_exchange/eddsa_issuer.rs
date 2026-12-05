//! ID-JAG `id_token` validation against a trusted issuer publishing both an
//! RSA and an `Ed25519` key: the header algorithm must match the algorithm
//! the `kid`'s key is bound to, and an `EdDSA` token signed by the
//! `Ed25519` key is admitted.

use jsonwebtoken::{Algorithm, Header, encode};
use serde_json::{Value, json};
use systemprompt_manifest::profile::TrustedIssuer;
use systemprompt_oauth_issuance::JwksCache;
use systemprompt_oauth_issuance::surface::IdentityConfigView;
use systemprompt_oauth_issuance::token_exchange::oidc::validate_oidc_subject;
use systemprompt_security::keys::TokenSigningKey;
use systemprompt_test_fixtures::{fixture_config, test_key};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Issuer {
    _server: MockServer,
    config: IdentityConfigView,
    rsa: TokenSigningKey,
    ed25519: TokenSigningKey,
}

async fn issuer() -> Issuer {
    let rsa = test_key(2);
    let ed25519 = TokenSigningKey::generate_ed25519().expect("ed25519 key");
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/jwks"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"keys": [rsa.jwk(), ed25519.jwk()]})),
        )
        .mount(&server)
        .await;
    let mut config = IdentityConfigView::of(&fixture_config("postgres://unused/unused"));
    config.trusted_issuers = vec![TrustedIssuer {
        issuer: server.uri(),
        jwks_uri: format!("{}/jwks", server.uri()),
        audience: "federated-client".to_owned(),
        typ_allowlist: vec![],
        allowed_client_ids: vec![],
        can_issue_id_jag: true,
        link: Default::default(),
    }];
    Issuer {
        _server: server,
        config,
        rsa,
        ed25519,
    }
}

fn claims(issuer: &Issuer) -> Value {
    let now = chrono::Utc::now().timestamp();
    json!({
        "iss": issuer.config.trusted_issuers[0].issuer,
        "aud": "federated-client",
        "sub": "enterprise-user",
        "iat": now,
        "exp": now + 300,
    })
}

fn sign(issuer: &Issuer, alg: Algorithm, kid: &str, key: &TokenSigningKey) -> String {
    let mut header = Header::new(alg);
    header.kid = Some(kid.to_owned());
    encode(
        &header,
        &claims(issuer),
        &key.encoding_key().expect("encoding key"),
    )
    .expect("sign")
}

async fn rejection(issuer: &Issuer, token: &str) -> String {
    validate_oidc_subject(token, &issuer.config, &JwksCache::new())
        .await
        .map(|_| ())
        .expect_err("expected rejection")
        .to_string()
}

#[tokio::test]
async fn an_rs256_id_token_naming_an_ed25519_kid_is_rejected() {
    let issuer = issuer().await;
    let token = sign(&issuer, Algorithm::RS256, issuer.ed25519.kid(), &issuer.rsa);

    let message = rejection(&issuer, &token).await;

    assert!(
        message.contains("does not match the issuer key"),
        "{message}"
    );
}

#[tokio::test]
async fn an_eddsa_id_token_naming_an_rsa_kid_is_rejected() {
    let issuer = issuer().await;
    let token = sign(&issuer, Algorithm::EdDSA, issuer.rsa.kid(), &issuer.ed25519);

    let message = rejection(&issuer, &token).await;

    assert!(
        message.contains("does not match the issuer key"),
        "{message}"
    );
}

#[tokio::test]
async fn an_eddsa_id_token_from_a_trusted_issuer_is_admitted() {
    let issuer = issuer().await;
    let token = sign(
        &issuer,
        Algorithm::EdDSA,
        issuer.ed25519.kid(),
        &issuer.ed25519,
    );

    validate_oidc_subject(&token, &issuer.config, &JwksCache::new())
        .await
        .expect("an EdDSA id_token signed by the issuer's Ed25519 key is admitted");
}
