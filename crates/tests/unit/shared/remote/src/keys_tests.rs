//! Keys, fingerprints, peer ids and the pairing QR.

use systemprompt_remote::bytes::to_base64url;
use systemprompt_remote::keys::{KeyPair, fingerprint, peer_id};
use systemprompt_remote::pairing::{
    PAIRING_SCHEME, Pairing, PairingRequest, allowed_instance, is_relay_token,
};
use systemprompt_remote::{MalformedPart, PairingRejection, RemoteError};

use super::support::{NOW, key};

fn pairing_for(instance: &str) -> Pairing {
    Pairing::create(PairingRequest {
        instance: instance.to_owned(),
        desktop_key: key().public,
        now: NOW,
        ttl_ms: 120_000,
        relay: None,
    })
    .unwrap()
}

fn qr(payload: &serde_json::Value) -> String {
    format!(
        "{PAIRING_SCHEME}{}",
        to_base64url(payload.to_string().as_bytes())
    )
}

fn malformed(text: &str) -> String {
    match Pairing::parse(text, NOW).unwrap_err() {
        RemoteError::Malformed {
            what: MalformedPart::Pairing,
            message,
        } => message,
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn fingerprints_and_peer_ids_are_stable_and_distinct() {
    let pair = key();
    let again = KeyPair::from_secret(pair.secret.clone()).unwrap();
    assert_eq!(again.public, pair.public);
    let text = fingerprint(&pair.public);
    let groups: Vec<&str> = text.split(' ').collect();
    assert_eq!(groups.len(), 5);
    assert!(
        groups
            .iter()
            .all(|group| group.len() == 4 && group.bytes().all(|b| b.is_ascii_hexdigit()))
    );
    assert_eq!(fingerprint(&again.public), text);
    assert_ne!(fingerprint(&key().public), text);
    assert_eq!(peer_id(&pair.public).as_bytes().len(), 16);
    assert_eq!(pair.public.peer_id().to_hex().len(), 32);
}

#[test]
fn a_known_key_has_the_typescript_peer_id_and_fingerprint() {
    // Why: SHA-256 of 32 zero bytes is 66687aad...; the TypeScript slices it the
    // same way.
    let zero = systemprompt_remote::PublicKey::from_bytes([0; 32]);
    assert_eq!(peer_id(&zero).to_hex(), "66687aadf862bd776c8fc18b8e9f8e20");
    assert_eq!(fingerprint(&zero), "6668 7aad f862 bd77 6c8f");
}

#[test]
fn a_pairing_survives_the_qr_text() {
    let value = pairing_for("https://ai.dynapps.es");
    let text = value.encode();
    assert!(text.starts_with("dynwork://pair#"));
    assert_eq!(Pairing::parse(&text, NOW).unwrap(), value);
    assert_ne!(
        pairing_for("https://a.b").token,
        pairing_for("https://a.b").token
    );
}

#[test]
fn the_qr_json_has_the_typescript_field_order() {
    let value = pairing_for("https://ai.dynapps.es");
    let text = value.encode();
    let json = systemprompt_remote::bytes::from_base64url(&text[PAIRING_SCHEME.len()..]).unwrap();
    let json = String::from_utf8(json).unwrap();
    let order: Vec<usize> = [
        "\"v\"",
        "\"instance\"",
        "\"desktopKey\"",
        "\"token\"",
        "\"expires\"",
    ]
    .iter()
    .map(|field| json.find(field).unwrap())
    .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(!json.contains("relay"));
}

#[test]
fn refuses_expired_and_unknown_versions() {
    let value = pairing_for("https://ai.dynapps.es");
    assert_eq!(
        Pairing::parse(&value.encode(), value.expires).unwrap_err(),
        RemoteError::PairingRejected {
            reason: PairingRejection::Expired
        }
    );
    let text = qr(&serde_json::json!({
        "v": 2, "instance": value.instance, "desktopKey": to_base64url(value.desktop_key.as_bytes()),
        "token": value.token.to_base64url(), "expires": value.expires,
    }));
    assert_eq!(
        Pairing::parse(&text, NOW).unwrap_err(),
        RemoteError::Incompatible {
            supported: "1".to_owned(),
            found: "2".to_owned()
        }
    );
}

#[test]
fn only_https_or_loopback_http_instances_are_allowed() {
    let cases = [
        ("https://ai.dynapps.es", true),
        ("https://ai.dynapps.es:8443/base", true),
        ("http://127.0.0.1:18201", true),
        ("http://localhost:18201", true),
        ("http://[::1]:18201", true),
        ("http://10.0.2.2:18201", false),
        ("http://ai.dynapps.es", false),
        ("http://127.0.0.1@evil.example", false),
        ("ftp://ai.dynapps.es", false),
        ("https://", false),
        ("https://host:123456", false),
        ("https://host/path?query", false),
    ];
    for (instance, allowed) in cases {
        assert_eq!(allowed_instance(instance), allowed, "{instance}");
        assert_eq!(
            Pairing::parse(&pairing_for(instance).encode(), NOW).is_ok(),
            allowed,
            "{instance}"
        );
    }
}

#[test]
fn refuses_codes_that_are_not_pairings_or_carry_wrong_sizes() {
    let value = pairing_for("https://ai.dynapps.es");
    let fields = |key: &str, token: &str| serde_json::json!({"v": 1, "instance": value.instance, "desktopKey": key, "token": token, "expires": value.expires});
    let good_key = to_base64url(value.desktop_key.as_bytes());
    assert_eq!(
        malformed("https://example.com"),
        "not a DynWork pairing code"
    );
    assert_eq!(malformed(&format!("{PAIRING_SCHEME}***")), "not base64url");
    assert_eq!(
        malformed(&qr(&serde_json::json!({"hello": 1}))),
        "unexpected payload"
    );
    assert_eq!(
        malformed(&qr(&fields(
            &to_base64url(&[0; 31]),
            &value.token.to_base64url()
        ))),
        "desktop key is not 32 bytes"
    );
    assert_eq!(
        malformed(&qr(&fields(&good_key, &to_base64url(&[0; 8])))),
        "token is not 32 bytes"
    );
}

#[test]
fn carries_the_relay_token_and_refuses_anything_else_there() {
    let relay = format!("sprp1_{}", to_base64url(&[7; 32]));
    assert!(is_relay_token(&relay));
    let mut value = pairing_for("https://ai.dynapps.es");
    value.relay = Some(relay.clone());
    assert_eq!(
        Pairing::parse(&value.encode(), NOW)
            .unwrap()
            .relay
            .as_deref(),
        Some(relay.as_str())
    );
    let plain = pairing_for("https://ai.dynapps.es");
    assert_eq!(Pairing::parse(&plain.encode(), NOW).unwrap().relay, None);
    for bad in [
        format!("dwr1_{}", &relay[5..]),
        relay[..relay.len() - 1].to_owned(),
        format!("{relay}A"),
        format!("sprp1_{}", "!".repeat(43)),
    ] {
        let mut broken = value.clone();
        broken.relay = Some(bad);
        assert_eq!(
            malformed(&broken.encode()),
            "relay token is not a pairing token"
        );
    }
}
