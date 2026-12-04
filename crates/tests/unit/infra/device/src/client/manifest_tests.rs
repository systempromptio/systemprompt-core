use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::json;
use systemprompt_device::client::{
    ClientError, Incompatibility, ManifestFetch, ManifestKey, open_manifest, verify,
};
use systemprompt_device::view::{KeyFingerprint, SyncErrorKind};
use systemprompt_identifiers::HostId;
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::manifest::{SignedManifestEnvelope, key_id_for_pubkey};

use crate::client::support::{FakeInstance, FakeResponse, jwt};

const USER: &str = "1ecce4e3-bc87-441d-b374-ea29bab88da8";
const ETAG: &str = "\"3322c4ddc2a08588fa10168039bf874590bf50cb59d7b03575ac042cc70ead90\"";

fn harness() -> HostId {
    HostId::new("harness")
}

fn payload(user: &str, schema: u32) -> String {
    format!(
        r#"{{"issued_at":"2026-11-01T09:12:31Z","managed_mcp_servers":[],"manifest_version":"2026-11-01T09:12:31Z-000001a19661c117","min_schema_version":{schema},"not_before":"2026-11-01T09:11:31Z","plugins":[],"revocations":[],"user_id":"{user}"}}"#
    )
}

fn signing_key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

fn manifest_key(seed: u8) -> ManifestKey {
    ManifestKey::from_raw(signing_key(seed).verifying_key().to_bytes())
}

fn envelope_json(signer: &SigningKey, payload_text: &str, served: &str) -> serde_json::Value {
    let signature = STANDARD.encode(signer.sign(payload_text.as_bytes()).to_bytes());
    let key_id = key_id_for_pubkey(&STANDARD.encode(signer.verifying_key().to_bytes()));
    json!({
        "payload": served,
        "signature": signature,
        "signatures": [{ "alg": "ed25519", "key_id": key_id, "sig_b64": signature }],
    })
}

#[tokio::test]
async fn manifests_verify_and_revalidate() {
    let signer = signing_key(7);
    let payload_text = payload(USER, 1);
    let envelope = envelope_json(&signer, &payload_text, &payload_text);
    let pubkey = STANDARD.encode(signer.verifying_key().to_bytes());
    let fake = FakeInstance::start(move |request| match request.path() {
        ApiPaths::BRIDGE_MANIFEST if request.header("if-none-match") == Some(ETAG) => {
            FakeResponse::status(304).header("ETag", ETAG)
        },
        ApiPaths::BRIDGE_MANIFEST => FakeResponse::json(200, &envelope).header("ETag", ETAG),
        ApiPaths::BRIDGE_PUBKEY => FakeResponse::json(200, &json!({ "pubkey": pubkey })),
        _ => FakeResponse::status(404),
    })
    .await;
    let client = fake.client();
    let key = client.pubkey().await.unwrap();
    assert_eq!(key, manifest_key(7));
    assert_eq!(
        key.fingerprint(),
        &KeyFingerprint::of_key(signer.verifying_key().as_bytes())
    );

    let fetched = client.manifest(&jwt(), &key, None, true).await.unwrap();
    let ManifestFetch::Fetched {
        envelope,
        manifest,
        etag,
    } = fetched
    else {
        panic!("expected a manifest");
    };
    assert_eq!(envelope.payload, payload_text);
    assert_eq!(manifest.user_id.as_str(), USER);
    assert_eq!(etag.as_deref(), Some(ETAG));
    let sent = fake.last();
    assert_eq!(
        sent.header("authorization"),
        Some("Bearer header.claims.signature")
    );
    assert_eq!(sent.header("cache-control"), Some("no-cache"));
    assert_eq!(
        open_manifest(&envelope, &key, &harness())
            .unwrap()
            .user_id
            .as_str(),
        USER
    );

    let again = client
        .manifest(&jwt(), &key, Some(ETAG), false)
        .await
        .unwrap();
    assert!(matches!(again, ManifestFetch::NotModified));
    assert!(fake.last().header("cache-control").is_none());
}

#[tokio::test]
async fn a_tampered_payload_is_refused() {
    let signer = signing_key(7);
    let tampered = envelope_json(&signer, &payload(USER, 1), &payload("someone-else", 1));
    let same_key = STANDARD.encode(signer.verifying_key().to_bytes());
    let fake = FakeInstance::start(move |request| match request.path() {
        ApiPaths::BRIDGE_MANIFEST => FakeResponse::json(200, &tampered),
        ApiPaths::BRIDGE_PUBKEY => FakeResponse::json(200, &json!({ "pubkey": same_key })),
        _ => FakeResponse::status(404),
    })
    .await;
    let error = fake
        .client()
        .manifest(&jwt(), &manifest_key(7), None, false)
        .await
        .unwrap_err();
    assert!(matches!(error, ClientError::SignatureInvalid { .. }));
    assert_eq!(error.sync_error_kind(), SyncErrorKind::BadSignature);
}

#[tokio::test]
async fn a_new_signing_key_is_a_key_change() {
    let rotated = signing_key(9);
    let payload_text = payload(USER, 1);
    let envelope = envelope_json(&rotated, &payload_text, &payload_text);
    let served = STANDARD.encode(rotated.verifying_key().to_bytes());
    let fake = FakeInstance::start(move |request| match request.path() {
        ApiPaths::BRIDGE_MANIFEST => FakeResponse::json(200, &envelope),
        ApiPaths::BRIDGE_PUBKEY => FakeResponse::json(200, &json!({ "pubkey": served })),
        _ => FakeResponse::status(404),
    })
    .await;
    let pinned = manifest_key(7);
    let error = fake
        .client()
        .manifest(&jwt(), &pinned, None, false)
        .await
        .unwrap_err();
    let ClientError::KeyChanged {
        pinned: was,
        offered,
    } = &error
    else {
        panic!("expected a key change, got {error:?}");
    };
    assert_eq!(was, pinned.fingerprint());
    assert_eq!(offered, manifest_key(9).fingerprint());
    assert_eq!(error.sync_error_kind(), SyncErrorKind::KeyChanged);
}

#[test]
fn a_newer_schema_is_incompatible_after_verification() {
    let signer = signing_key(7);
    let payload_text = payload(USER, 2);
    let envelope: SignedManifestEnvelope =
        serde_json::from_value(envelope_json(&signer, &payload_text, &payload_text)).unwrap();
    let error = open_manifest(&envelope, &manifest_key(7), &harness()).unwrap_err();
    assert!(matches!(
        error,
        ClientError::Incompatible {
            what: Incompatibility::ManifestSchema { found: 2 },
            ..
        }
    ));
    let mut forged: SignedManifestEnvelope =
        serde_json::from_value(envelope_json(&signer, &payload_text, &payload_text)).unwrap();
    forged.signatures[0].sig_b64 = "not base64!".to_owned();
    assert!(matches!(
        open_manifest(&forged, &manifest_key(7), &harness()),
        Err(ClientError::SignatureInvalid { .. })
    ));
}

#[test]
fn manifest_keys_round_trip_and_hide_their_bytes() {
    let key = manifest_key(7);
    let encoded = key.to_base64();
    let decoded = ManifestKey::from_base64(&encoded).unwrap();
    assert_eq!(decoded, key);
    assert_eq!(decoded.raw(), &signing_key(7).verifying_key().to_bytes());
    assert!(ManifestKey::from_base64("not a key").is_err());
    let shown = format!("{key:?}");
    assert!(shown.contains(key.fingerprint().as_str()));
    assert!(!shown.contains(&encoded));
}

#[test]
fn verification_is_over_the_exact_signed_bytes() {
    let signer = signing_key(7);
    let payload_text = payload(USER, 1);
    let exact: SignedManifestEnvelope =
        serde_json::from_value(envelope_json(&signer, &payload_text, &payload_text)).unwrap();
    assert!(verify(&exact, &manifest_key(7)).is_ok());
    let respaced = payload_text.replace(',', ", ");
    let altered: SignedManifestEnvelope =
        serde_json::from_value(envelope_json(&signer, &payload_text, &respaced)).unwrap();
    assert!(matches!(
        verify(&altered, &manifest_key(7)),
        Err(ClientError::SignatureInvalid { .. })
    ));
    assert!(matches!(
        verify(&exact, &manifest_key(8)),
        Err(ClientError::SignatureInvalid { .. })
    ));
}

fn forward_payload() -> String {
    format!(
        r#"{{"enabled_hosts":["harness","Some Future Host"],"host_extensions":{{"harness":["drive","Not An Id"],"Some Future Host":["brain"]}},"host_model_protocols":{{"harness":["openai"],"Some Future Host":["x"]}},"issued_at":"2026-11-01T09:12:31Z","managed_mcp_servers":[{{"name":"","url":"https://sp.example.com/a"}},{{"name":"docs","url":"not a url"}},{{"id":"","name":"notes","url":"https://sp.example.com/n"}},{{"name":"kept","url":"https://sp.example.com/k"}}],"manifest_version":"2026-11-01T09:12:31Z-000001a19661c117","min_schema_version":1,"not_before":"2026-11-01T09:11:31Z","plugins":[{{"files":[],"id":"../escape","sha256":"{DIGEST}","version":"1.0.0"}},{{"files":[],"id":"commons","sha256":"{DIGEST}","version":"1.0.0"}}],"revocations":[],"user_id":"{USER}"}}"#
    )
}

const DIGEST: &str = "3322c4ddc2a08588fa10168039bf874590bf50cb59d7b03575ac042cc70ead90";

#[test]
fn malformed_host_and_entry_ids_are_skipped_after_verification() {
    let signer = signing_key(7);
    let payload_text = forward_payload();
    let envelope: SignedManifestEnvelope =
        serde_json::from_value(envelope_json(&signer, &payload_text, &payload_text)).unwrap();
    let manifest = open_manifest(&envelope, &manifest_key(7), &harness()).unwrap();
    assert_eq!(envelope.payload, payload_text);
    assert_eq!(manifest.enabled_hosts, [harness()]);
    assert_eq!(
        manifest.host_extensions.keys().collect::<Vec<_>>(),
        [&harness()]
    );
    let extensions: Vec<&str> = manifest
        .extensions_for(&harness())
        .unwrap()
        .iter()
        .map(HostExtensionId::as_str)
        .collect();
    assert_eq!(extensions, ["drive"]);
    assert_eq!(
        manifest.host_model_protocols.keys().collect::<Vec<_>>(),
        [&harness()]
    );
    let plugins: Vec<&str> = manifest.plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(plugins, ["commons"]);
    let servers: Vec<&str> = manifest
        .managed_mcp_servers
        .iter()
        .map(|server| server.name.as_str())
        .collect();
    assert_eq!(servers, ["kept"]);
}

#[test]
fn a_payload_with_the_unreadable_entries_removed_does_not_verify() {
    let signer = signing_key(7);
    let payload_text = forward_payload();
    let pruned = payload_text
        .replace(r#""harness","Some Future Host""#, r#""harness""#)
        .replace(r#""drive","Not An Id""#, r#""drive""#);
    assert_ne!(pruned, payload_text);
    let altered: SignedManifestEnvelope =
        serde_json::from_value(envelope_json(&signer, &payload_text, &pruned)).unwrap();
    assert!(matches!(
        open_manifest(&altered, &manifest_key(7), &harness()),
        Err(ClientError::SignatureInvalid { .. })
    ));
}

#[test]
fn a_malformed_field_outside_the_tolerated_ones_still_fails_the_manifest() {
    let signer = signing_key(7);
    for (from, to) in [
        (
            format!(r#""user_id":"{USER}""#),
            r#""user_id":"has space""#.to_owned(),
        ),
        (
            format!(r#""id":"commons","sha256":"{DIGEST}""#),
            r#""id":"commons","sha256":"ABC""#.to_owned(),
        ),
        (
            r#""revocations":[]"#.to_owned(),
            r#""revocations":null"#.to_owned(),
        ),
    ] {
        let payload_text = forward_payload().replace(&from, &to);
        assert!(payload_text.contains(&to));
        let envelope: SignedManifestEnvelope =
            serde_json::from_value(envelope_json(&signer, &payload_text, &payload_text)).unwrap();
        assert!(
            matches!(
                open_manifest(&envelope, &manifest_key(7), &harness()),
                Err(ClientError::Protocol { .. })
            ),
            "{to}"
        );
    }
}
