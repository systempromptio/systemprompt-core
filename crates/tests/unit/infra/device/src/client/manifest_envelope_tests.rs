use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::json;
use systemprompt_device::client::{ClientError, ManifestKey, SignatureRefusal, verify};
use systemprompt_models::bridge::ids::ManifestSignature;
use systemprompt_models::bridge::manifest::{
    EnvelopeSignature, ManifestSigAlg, PinnedSignatureError, SignedManifestEnvelope,
    key_id_for_pubkey,
};

const PAYLOAD: &str = r#"{"manifest_version":"2026-11-01T09:12:31Z-000001a19661c117"}"#;

fn pinned() -> SigningKey {
    SigningKey::from_bytes(&[7u8; 32])
}

fn manifest_key() -> ManifestKey {
    ManifestKey::from_raw(pinned().verifying_key().to_bytes())
}

fn signature_over(signer: &SigningKey, payload: &str) -> String {
    STANDARD.encode(signer.sign(payload.as_bytes()).to_bytes())
}

fn ed25519_of(signer: &SigningKey, payload: &str) -> EnvelopeSignature {
    EnvelopeSignature {
        alg: ManifestSigAlg::Ed25519,
        key_id: key_id_for_pubkey(&STANDARD.encode(signer.verifying_key().to_bytes())),
        sig_b64: signature_over(signer, payload),
    }
}

fn unknown_entry() -> EnvelopeSignature {
    EnvelopeSignature {
        alg: ManifestSigAlg::Unknown,
        key_id: "pq-key".to_owned(),
        sig_b64: STANDARD.encode([3u8; 128]),
    }
}

fn sealed(signatures: Vec<EnvelopeSignature>) -> SignedManifestEnvelope {
    SignedManifestEnvelope {
        payload: PAYLOAD.to_owned(),
        signature: ManifestSignature::new(signature_over(&pinned(), PAYLOAD)),
        signatures,
    }
}

fn refusal(envelope: &SignedManifestEnvelope) -> SignatureRefusal {
    match verify(envelope, &manifest_key()) {
        Err(ClientError::SignatureInvalid { reason, .. }) => reason,
        other => panic!("expected a refused signature, got {other:?}"),
    }
}

#[test]
fn a_pinned_ed25519_entry_verifies() {
    verify(
        &sealed(vec![ed25519_of(&pinned(), PAYLOAD)]),
        &manifest_key(),
    )
    .unwrap();
}

#[test]
fn an_envelope_without_a_signature_list_is_refused_despite_a_valid_legacy_signature() {
    let envelope: SignedManifestEnvelope = serde_json::from_value(json!({
        "payload": PAYLOAD,
        "signature": signature_over(&pinned(), PAYLOAD),
    }))
    .unwrap();
    assert!(envelope.signatures.is_empty());
    assert!(matches!(
        refusal(&envelope),
        SignatureRefusal::Unpinned(PinnedSignatureError::NoSignatures)
    ));
}

#[test]
fn an_empty_signature_list_is_refused() {
    assert!(matches!(
        refusal(&sealed(Vec::new())),
        SignatureRefusal::Unpinned(PinnedSignatureError::NoSignatures)
    ));
}

#[test]
fn only_a_foreign_key_id_is_refused() {
    let foreign = SigningKey::from_bytes(&[9u8; 32]);
    let SignatureRefusal::Unpinned(PinnedSignatureError::MissingPinned { key_id }) =
        refusal(&sealed(vec![ed25519_of(&foreign, PAYLOAD)]))
    else {
        panic!("expected the pinned key's signature to be missing");
    };
    assert_eq!(key_id, key_id_for_pubkey(&manifest_key().to_base64()));
}

#[test]
fn only_an_unknown_algorithm_is_refused() {
    assert!(matches!(
        refusal(&sealed(vec![unknown_entry()])),
        SignatureRefusal::Unpinned(PinnedSignatureError::MissingPinned { .. })
    ));
}

#[test]
fn an_invalid_pinned_entry_beside_a_valid_one_is_refused() {
    let envelope = sealed(vec![
        ed25519_of(&pinned(), PAYLOAD),
        ed25519_of(&pinned(), "another payload"),
    ]);
    assert!(matches!(refusal(&envelope), SignatureRefusal::Mismatch(_)));
}

#[test]
fn an_unknown_algorithm_beside_a_valid_entry_is_ignored() {
    let envelope = sealed(vec![unknown_entry(), ed25519_of(&pinned(), PAYLOAD)]);
    verify(&envelope, &manifest_key()).unwrap();
}

#[test]
fn a_truncated_pinned_entry_is_refused() {
    let mut entry = ed25519_of(&pinned(), PAYLOAD);
    entry.sig_b64 = STANDARD.encode([1u8; 32]);
    assert!(matches!(
        refusal(&sealed(vec![entry])),
        SignatureRefusal::Length(32)
    ));
}
