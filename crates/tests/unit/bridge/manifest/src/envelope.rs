use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use ed25519_dalek::{Signer, SigningKey};
use systemprompt_bridge::gateway::manifest::{
    EnvelopeSignature, MANIFEST_INLINE_SCHEMA_VERSION, MANIFEST_SCHEMA_VERSION, ManifestError,
    ManifestSigAlg, SignedManifestBuilder, SignedManifestEnvelope, decode_payload,
    key_id_for_pubkey, verify_envelope,
};
use systemprompt_bridge::gateway::manifest_version::ManifestVersion;
use systemprompt_bridge::ids::ManifestSignature;
use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::host::HostKind;
use systemprompt_test_fixtures::unique_user_id;

fn version(s: &str) -> ManifestVersion {
    ManifestVersion::try_new(s).expect("valid manifest version literal")
}

fn payload_value() -> serde_json::Value {
    payload_value_for(&unique_user_id("envelope"))
}

fn payload_value_for(user_id: &UserId) -> serde_json::Value {
    let manifest = SignedManifestBuilder::new(
        version("2026-04-22T00:00:00Z-01abcdef"),
        chrono::DateTime::parse_from_rfc3339("2026-04-22T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        chrono::DateTime::parse_from_rfc3339("2026-04-22T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        user_id.clone(),
    )
    .with_enabled_hosts(vec![HostKind::ClaudeDesktop])
    .build();
    serde_json::to_value(&manifest).expect("manifest serializes")
}

fn envelope(payload: &serde_json::Value) -> SignedManifestEnvelope {
    SignedManifestEnvelope {
        payload: payload.to_string(),
        signature: ManifestSignature::new(""),
        signatures: Vec::new(),
    }
}

#[test]
fn decode_payload_round_trips_builder_manifest() {
    let user_id = unique_user_id("envelope");
    let manifest = decode_payload(&envelope(&payload_value_for(&user_id))).expect("decodes");
    assert_eq!(manifest.user_id, user_id);
    assert_eq!(manifest.min_schema_version, MANIFEST_INLINE_SCHEMA_VERSION);
    assert_eq!(manifest.enabled_hosts, vec![HostKind::ClaudeDesktop.id()]);
}

#[test]
fn decode_payload_ignores_unknown_fields() {
    let user_id = unique_user_id("envelope");
    let mut payload = payload_value_for(&user_id);
    payload["field_from_a_future_gateway"] = serde_json::json!({"nested": [1, 2, 3]});
    let manifest = decode_payload(&envelope(&payload)).expect("unknown fields tolerated");
    assert_eq!(manifest.user_id, user_id);
}

#[test]
fn decode_payload_rejects_schema_newer_than_supported() {
    let mut payload = payload_value();
    payload["min_schema_version"] = serde_json::json!(MANIFEST_SCHEMA_VERSION + 1);
    let err = decode_payload(&envelope(&payload)).expect_err("must refuse newer schema");
    match err {
        ManifestError::SchemaTooNew {
            required,
            supported,
        } => {
            assert_eq!(required, MANIFEST_SCHEMA_VERSION + 1);
            assert_eq!(supported, MANIFEST_SCHEMA_VERSION);
        },
        other => panic!("expected SchemaTooNew, got {other:?}"),
    }
}

#[test]
fn decode_payload_missing_schema_version_defaults_to_zero() {
    let mut payload = payload_value();
    payload
        .as_object_mut()
        .expect("payload is an object")
        .remove("min_schema_version");
    let manifest = decode_payload(&envelope(&payload)).expect("pre-versioned payloads decode");
    assert_eq!(manifest.min_schema_version, 0);
}

#[test]
fn decode_payload_rejects_malformed_json() {
    let env = SignedManifestEnvelope {
        payload: "{ not a manifest".to_owned(),
        signature: ManifestSignature::new(""),
        signatures: Vec::new(),
    };
    let err = decode_payload(&env).expect_err("malformed payload must fail");
    assert!(matches!(err, ManifestError::PayloadParse(_)), "got {err:?}");
}

fn pinned_key() -> SigningKey {
    SigningKey::from_bytes(&[42u8; 32])
}

fn pubkey(key: &SigningKey) -> String {
    B64.encode(key.verifying_key().to_bytes())
}

fn signature_over(key: &SigningKey, payload: &str) -> String {
    B64.encode(key.sign(payload.as_bytes()).to_bytes())
}

fn entry(alg: ManifestSigAlg, key_id: String, sig_b64: String) -> EnvelopeSignature {
    EnvelopeSignature {
        alg,
        key_id,
        sig_b64,
    }
}

fn ed25519_of(key: &SigningKey, payload: &str) -> EnvelopeSignature {
    entry(
        ManifestSigAlg::Ed25519,
        key_id_for_pubkey(&pubkey(key)),
        signature_over(key, payload),
    )
}

fn unknown_entry() -> EnvelopeSignature {
    entry(
        ManifestSigAlg::Unknown,
        "pq-key".to_owned(),
        B64.encode([3u8; 128]),
    )
}

fn signed(signatures: impl FnOnce(&str) -> Vec<EnvelopeSignature>) -> SignedManifestEnvelope {
    let payload = payload_value().to_string();
    let key = pinned_key();
    SignedManifestEnvelope {
        signature: ManifestSignature::new(signature_over(&key, &payload)),
        signatures: signatures(&payload),
        payload,
    }
}

fn verify(envelope: &SignedManifestEnvelope) -> Result<(), ManifestError> {
    verify_envelope(envelope, &pubkey(&pinned_key()))
}

#[test]
fn a_valid_ed25519_signature_from_the_pinned_key_passes() {
    let env = signed(|payload| vec![ed25519_of(&pinned_key(), payload)]);
    verify(&env).expect("the pinned key's signature verifies");
}

#[test]
fn an_empty_signature_list_is_refused_as_an_old_gateway() {
    let env = signed(|_| Vec::new());
    let err = verify(&env).expect_err("no signature list");
    assert!(matches!(err, ManifestError::NoSignatures), "got {err:?}");
    assert!(err.to_string().contains("upgraded"), "{err}");
}

#[test]
fn only_an_unknown_algorithm_entry_is_missing_the_pinned_signature() {
    let env = signed(|_| vec![unknown_entry()]);
    let err = verify(&env).expect_err("no ed25519 entry");
    assert!(
        matches!(err, ManifestError::MissingPinnedSignature { .. }),
        "got {err:?}"
    );
}

#[test]
fn an_unknown_entry_beside_a_valid_ed25519_entry_passes() {
    let env = signed(|payload| vec![unknown_entry(), ed25519_of(&pinned_key(), payload)]);
    verify(&env).expect("unknown algorithms are skipped");
}

#[test]
fn an_unknown_entry_does_not_rescue_an_invalid_ed25519_entry() {
    let env = signed(|_| {
        vec![
            unknown_entry(),
            ed25519_of(&pinned_key(), "another payload"),
        ]
    });
    let err = verify(&env).expect_err("a bad pinned signature fails");
    assert!(matches!(err, ManifestError::Verify(_)), "got {err:?}");
}

#[test]
fn an_ed25519_entry_under_another_key_id_is_missing_the_pinned_signature() {
    let other = SigningKey::from_bytes(&[7u8; 32]);
    let env = signed(|payload| vec![ed25519_of(&other, payload)]);
    let err = verify(&env).expect_err("another key's signature is not the pinned one");
    match err {
        ManifestError::MissingPinnedSignature { key_id } => {
            assert_eq!(key_id, key_id_for_pubkey(&pubkey(&pinned_key())));
        },
        other => panic!("expected MissingPinnedSignature, got {other:?}"),
    }
}

#[test]
fn every_pinned_entry_must_verify() {
    let env = signed(|payload| {
        vec![
            ed25519_of(&pinned_key(), payload),
            ed25519_of(&pinned_key(), "a different payload"),
        ]
    });
    let err = verify(&env).expect_err("one bad pinned entry fails the envelope");
    assert!(matches!(err, ManifestError::Verify(_)), "got {err:?}");
}

#[test]
fn a_truncated_signature_is_refused() {
    let env = signed(|payload| {
        let mut good = ed25519_of(&pinned_key(), payload);
        good.sig_b64.truncate(good.sig_b64.len() / 2);
        vec![good]
    });
    let err = verify(&env).expect_err("truncated signature");
    assert!(
        matches!(
            err,
            ManifestError::SignatureBase64(_) | ManifestError::SignatureLength(_)
        ),
        "got {err:?}"
    );
}

#[test]
fn the_json_of_a_gateway_without_a_signature_list_is_refused() {
    let payload = payload_value().to_string();
    let json = serde_json::json!({
        "payload": payload,
        "signature": signature_over(&pinned_key(), &payload),
    });
    let env: SignedManifestEnvelope =
        serde_json::from_value(json).expect("an older envelope still parses");
    assert!(env.signatures.is_empty());
    let err = verify(&env).expect_err("the legacy signature field is never read");
    assert!(matches!(err, ManifestError::NoSignatures), "got {err:?}");
}
