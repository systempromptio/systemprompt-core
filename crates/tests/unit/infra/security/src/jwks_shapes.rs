//! JWKS documents as real identity providers publish them (RFC 7517).
//!
//! Each fixture keeps the provider's member set — Entra ID's `x5t` / `x5c` /
//! `issuer` / `cloud_instance_name` with no `alg`, Google's `alg` + `use`,
//! Okta's and Auth0's extras, and sets mixing `EC` / `OKP` / encryption keys —
//! and asserts the set parses to exactly the keys an RS256, ES256 or EdDSA
//! verifier may use.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::Algorithm;
use systemprompt_security::keys::{
    Jwk, Jwks, JwksClient, TokenSigningKey, VerificationKey, VerificationKeySet,
};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn rsa_parts() -> (String, String) {
    let jwk = systemprompt_test_fixtures::next_test_key().jwk();
    (jwk.n.expect("modulus"), jwk.e.expect("exponent"))
}

fn okp_member(kid: &str, x_len: usize) -> serde_json::Value {
    serde_json::json!({
        "kty": "OKP", "crv": "Ed25519", "kid": kid,
        "x": URL_SAFE_NO_PAD.encode(vec![7_u8; x_len])
    })
}

fn kids(jwks: &VerificationKeySet) -> Vec<&str> {
    jwks.keys.iter().map(VerificationKey::kid).collect()
}

fn entra_jwks(n: &str, e: &str) -> serde_json::Value {
    serde_json::json!({
        "keys": [
            {
                "kty": "RSA",
                "use": "sig",
                "kid": "JYhAcTPMZ_LX6DBlOWQ7Hn0NeXE",
                "x5t": "JYhAcTPMZ_LX6DBlOWQ7Hn0NeXE",
                "n": n,
                "e": e,
                "x5c": ["MIIC/jCCAeagAwIBAgIJAOCJOVRxNKcNMA0GCSqGSIb3DQEBCwUA"],
                "issuer": "https://login.microsoftonline.com/{tenantid}/v2.0",
                "cloud_instance_name": "microsoftonline.com"
            },
            {
                "kty": "RSA",
                "use": "sig",
                "kid": "L1KfKFI_jnXbwWc22xZxw1sUHH0",
                "x5t": "L1KfKFI_jnXbwWc22xZxw1sUHH0",
                "n": n,
                "e": e,
                "x5c": ["MIIC/TCCAeWgAwIBAgIIUd7j/OIahkYwDQYJKoZIhvcNAQELBQAw"],
                "issuer": "https://login.microsoftonline.com/{tenantid}/v2.0"
            }
        ]
    })
}

#[test]
fn entra_jwks_without_alg_parses_every_key() {
    let (n, e) = rsa_parts();
    let jwks: VerificationKeySet =
        serde_json::from_value(entra_jwks(&n, &e)).expect("Entra JWKS parses");
    assert_eq!(
        kids(&jwks),
        ["JYhAcTPMZ_LX6DBlOWQ7Hn0NeXE", "L1KfKFI_jnXbwWc22xZxw1sUHH0"]
    );
    assert!(jwks.keys.iter().all(|k| k.algorithm() == Algorithm::RS256));
}

#[test]
fn google_jwks_parses() {
    let (n, e) = rsa_parts();
    let doc = serde_json::json!({
        "keys": [
            {"kty": "RSA", "alg": "RS256", "use": "sig", "kid": "g-1", "n": n, "e": e},
            {"e": e, "kty": "RSA", "kid": "g-2", "n": n, "alg": "RS256", "use": "sig"}
        ]
    });
    let jwks: VerificationKeySet = serde_json::from_value(doc).expect("Google JWKS parses");
    assert_eq!(kids(&jwks), ["g-1", "g-2"]);
}

#[test]
fn okta_and_auth0_jwks_parse() {
    let (n, e) = rsa_parts();
    let okta = serde_json::json!({
        "keys": [{"kty": "RSA", "alg": "RS256", "kid": "okta-1", "use": "sig", "e": e, "n": n}]
    });
    let auth0 = serde_json::json!({
        "keys": [{
            "kty": "RSA", "use": "sig", "n": n, "e": e, "kid": "auth0-1",
            "x5t": "abc", "x5c": ["MIIDDTCCAfWgAwIBAgIJ"], "alg": "RS256"
        }]
    });
    let okta: VerificationKeySet = serde_json::from_value(okta).expect("Okta JWKS parses");
    let auth0: VerificationKeySet = serde_json::from_value(auth0).expect("Auth0 JWKS parses");
    assert_eq!(kids(&okta), ["okta-1"]);
    assert_eq!(kids(&auth0), ["auth0-1"]);
}

#[test]
fn keys_no_verifier_may_use_are_dropped_not_fatal() {
    let (n, e) = rsa_parts();
    let doc = serde_json::json!({
        "keys": [
            {"kty": "EC", "crv": "P-256", "kid": "ec-1", "use": "sig", "alg": "ES256",
             "x": "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
             "y": "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"},
            {"kty": "OKP", "crv": "Ed25519", "kid": "okp-1",
             "x": "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"},
            {"kty": "OKP", "crv": "X25519", "kid": "okp-x25519",
             "x": "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"},
            {"kty": "OKP", "crv": "Ed25519", "kid": "okp-es256", "alg": "ES256",
             "x": "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"},
            {"kty": "OKP", "crv": "Ed25519", "kid": "okp-no-x"},
            {"kty": "RSA", "use": "enc", "kid": "enc-1", "n": n, "e": e},
            {"kty": "RSA", "key_ops": ["encrypt"], "kid": "ops-enc", "n": n, "e": e},
            {"kty": "RSA", "alg": "RS512", "kid": "rs512", "n": n, "e": e},
            {"kty": "RSA", "use": "sig", "n": n, "e": e},
            {"kty": "RSA", "kid": "no-modulus", "e": e},
            {"kty": "RSA", "kid": "rsa-ok", "key_ops": ["verify"], "n": n, "e": e},
            {"kty": "EC", "crv": "P-384", "kid": "p384", "use": "sig",
             "x": "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
             "y": "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"},
            {"kty": "EC", "crv": "P-256", "kid": "ec-es384", "alg": "ES384",
             "x": "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
             "y": "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"},
            {"kty": "EC", "crv": "P-256", "kid": "ec-no-y",
             "x": "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU"},
            {"kty": "RSA", "alg": "ES256", "kid": "rsa-es256", "n": n, "e": e},
            "not even an object"
        ]
    });
    let jwks: VerificationKeySet = serde_json::from_value(doc).expect("mixed JWKS parses");
    assert_eq!(kids(&jwks), ["ec-1", "okp-1", "rsa-ok"]);
    let algorithms: Vec<_> = jwks.keys.iter().map(VerificationKey::algorithm).collect();
    assert_eq!(
        algorithms,
        [Algorithm::ES256, Algorithm::EdDSA, Algorithm::RS256]
    );
    assert!(jwks.keys.iter().all(|k| k.decoding_key().is_ok()));
}

#[test]
fn a_document_without_keys_is_still_an_error() {
    assert!(serde_json::from_value::<VerificationKeySet>(serde_json::json!({"kids": []})).is_err());
}

#[test]
fn published_jwks_round_trips() {
    let signing = systemprompt_test_fixtures::next_test_key();
    let jwks = signing.jwks();
    let wire = serde_json::to_string(&jwks).expect("serialize");
    let parsed: VerificationKeySet = serde_json::from_str(&wire).expect("parse");
    assert_eq!(parsed, VerificationKeySet::from(&jwks));
}

#[test]
fn published_rsa_jwk_serialises_in_the_fixed_member_order() {
    let signing = systemprompt_test_fixtures::next_test_key();
    let jwk = Jwk {
        kid: "kid-1".to_owned(),
        ..signing.jwk()
    };
    let wire = serde_json::to_string(&jwk).expect("serialize");
    assert_eq!(
        wire,
        format!(
            r#"{{"kty":"RSA","alg":"RS256","use":"sig","kid":"kid-1","n":"{}","e":"{}"}}"#,
            jwk.n.as_deref().expect("modulus"),
            jwk.e.as_deref().expect("exponent")
        )
    );
}

#[test]
fn published_ed25519_jwk_serialises_as_an_okp_member() {
    let signing = TokenSigningKey::generate_ed25519().expect("ed25519 key");
    let jwk = signing.jwk();
    let x = jwk.x.clone().expect("public key member");
    assert_eq!(URL_SAFE_NO_PAD.decode(&x).expect("base64url").len(), 32);
    let wire = serde_json::to_string(&jwk).expect("serialize");
    assert_eq!(
        wire,
        format!(
            r#"{{"kty":"OKP","crv":"Ed25519","alg":"EdDSA","use":"sig","kid":"{}","x":"{}"}}"#,
            signing.kid(),
            x
        )
    );
}

#[test]
fn a_published_set_mixing_rsa_and_okp_keys_keeps_both_members() {
    let rsa = systemprompt_test_fixtures::next_test_key();
    let ed25519 = TokenSigningKey::generate_ed25519().expect("ed25519 key");
    let jwks = Jwks {
        keys: vec![rsa.jwk(), ed25519.jwk()],
    };
    let wire = serde_json::to_value(&jwks).expect("serialize");
    let members = wire["keys"].as_array().expect("keys array");
    assert_eq!(members.len(), 2);
    assert_eq!(members[0]["kty"], "RSA");
    assert_eq!(members[0]["alg"], "RS256");
    assert!(members[0].get("crv").is_none() && members[0].get("x").is_none());
    assert_eq!(members[1]["kty"], "OKP");
    assert_eq!(members[1]["crv"], "Ed25519");
    assert_eq!(members[1]["alg"], "EdDSA");
    assert!(members[1].get("n").is_none() && members[1].get("e").is_none());

    let reread: Vec<Jwk> = serde_json::from_value(wire["keys"].clone()).expect("reread");
    assert_eq!(reread, jwks.keys);
}

#[test]
fn an_issuer_reading_a_published_set_verifies_a_token_from_its_ed25519_key() {
    let rsa = systemprompt_test_fixtures::next_test_key();
    let ed25519 = TokenSigningKey::generate_ed25519().expect("ed25519 key");
    let jwks = Jwks {
        keys: vec![rsa.jwk(), ed25519.jwk()],
    };
    let wire = serde_json::to_string(&jwks).expect("serialize");
    let parsed: VerificationKeySet = serde_json::from_str(&wire).expect("parse");
    assert_eq!(kids(&parsed), [rsa.kid(), ed25519.kid()]);
    assert_eq!(parsed, VerificationKeySet::from(&jwks));

    let mut header = jsonwebtoken::Header::new(Algorithm::EdDSA);
    header.kid = Some(ed25519.kid().to_owned());
    let claims = serde_json::json!({"sub": "federated", "exp": 4_102_444_800_u64});
    let token = jsonwebtoken::encode(&header, &claims, &ed25519.encoding_key().expect("key"))
        .expect("sign");
    let key = &parsed.keys[1];
    assert_eq!(key.algorithm(), Algorithm::EdDSA);
    let verified = jsonwebtoken::decode::<serde_json::Value>(
        &token,
        &key.decoding_key().expect("decoding key"),
        &jsonwebtoken::Validation::new(key.algorithm()),
    )
    .expect("the EdDSA token verifies under the parsed key");
    assert_eq!(verified.claims["sub"], "federated");

    let under_rsa = jsonwebtoken::decode::<serde_json::Value>(
        &token,
        &parsed.keys[0].decoding_key().expect("rsa decoding key"),
        &jsonwebtoken::Validation::new(parsed.keys[0].algorithm()),
    );
    assert!(
        under_rsa.is_err(),
        "an RSA key never verifies an EdDSA token"
    );
}

#[test]
fn an_ed25519_key_whose_x_is_not_32_bytes_is_dropped() {
    let doc = serde_json::json!({
        "keys": [okp_member("x-31", 31), okp_member("x-32", 32), okp_member("x-33", 33)]
    });
    let jwks: VerificationKeySet = serde_json::from_value(doc).expect("OKP JWKS parses");
    assert_eq!(kids(&jwks), ["x-32"]);
}

#[test]
fn a_published_jwk_yields_a_key_only_for_signature_use_and_its_bound_algorithm() {
    let ed25519 = TokenSigningKey::generate_ed25519().expect("ed25519 key");
    let jwk = ed25519.jwk();
    assert!(jwk.verification_key().is_some());
    let encryption = Jwk {
        use_: "enc".to_owned(),
        ..jwk.clone()
    };
    assert_eq!(encryption.verification_key(), None);
    let rebound = Jwk {
        alg: "ES256".to_owned(),
        ..jwk.clone()
    };
    assert_eq!(rebound.verification_key(), None);
    let short = Jwk {
        x: Some(URL_SAFE_NO_PAD.encode([7_u8; 31])),
        ..jwk
    };
    assert_eq!(short.verification_key(), None);
}

#[tokio::test]
async fn jwks_client_resolves_a_kid_from_an_entra_shaped_document() {
    let server = MockServer::start().await;
    let (n, e) = rsa_parts();
    Mock::given(method("GET"))
        .and(path("/common/discovery/v2.0/keys"))
        .respond_with(ResponseTemplate::new(200).set_body_json(entra_jwks(&n, &e)))
        .mount(&server)
        .await;
    let host = url::Url::parse(&server.uri())
        .expect("uri")
        .host_str()
        .expect("host")
        .to_owned();
    let client = JwksClient::new(vec![host]);
    let jwk = client
        .fetch_at(
            "https://login.microsoftonline.com/tenant/v2.0",
            &format!("{}/common/discovery/v2.0/keys", server.uri()),
            "L1KfKFI_jnXbwWc22xZxw1sUHH0",
        )
        .await
        .expect("Entra kid resolves");
    assert!(matches!(jwk, VerificationKey::Rsa { n: ref got, .. } if *got == n));
}
