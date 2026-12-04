use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::Deserialize;
use systemprompt_bridge::gateway::manifest::{
    EnvelopeSignature, ManifestSigAlg, SignedManifestEnvelope, key_id_for_pubkey,
};
use systemprompt_bridge::ids::ManifestSignature;

#[derive(Deserialize)]
struct InstalledBridgeEnvelope {
    payload: String,
    signature: String,
}

fn gateway_key() -> SigningKey {
    SigningKey::from_bytes(&[42u8; 32])
}

fn gateway_json() -> String {
    let key = gateway_key();
    let payload = r#"{"manifest_version":"2026-04-22T00:00:00Z-01abcdef","plugins":[]}"#.to_owned();
    let sig = B64.encode(key.sign(payload.as_bytes()).to_bytes());
    let envelope = SignedManifestEnvelope {
        payload,
        signature: ManifestSignature::new(sig.clone()),
        signatures: vec![EnvelopeSignature {
            alg: ManifestSigAlg::Ed25519,
            key_id: key_id_for_pubkey(&B64.encode(key.verifying_key().to_bytes())),
            sig_b64: sig,
        }],
    };
    let mut value = serde_json::to_value(&envelope).expect("envelope serializes");
    value["signatures"]
        .as_array_mut()
        .expect("signatures is a list")
        .push(serde_json::json!({
            "alg": "ml-dsa-65",
            "key_id": "pq-key",
            "sig_b64": B64.encode([5u8; 64]),
        }));
    value.to_string()
}

#[test]
fn an_installed_bridge_reads_and_verifies_the_new_gateway_envelope() {
    let installed: InstalledBridgeEnvelope =
        serde_json::from_str(&gateway_json()).expect("the frozen envelope shape still parses");
    let sig: [u8; 64] = B64
        .decode(&installed.signature)
        .expect("base64 signature")
        .try_into()
        .expect("64 signature bytes");
    let key: VerifyingKey = gateway_key().verifying_key();
    key.verify_strict(installed.payload.as_bytes(), &Signature::from_bytes(&sig))
        .expect("the compatibility signature verifies on an installed bridge");
}

#[test]
fn a_future_algorithm_entry_parses_as_unknown() {
    let envelope: SignedManifestEnvelope =
        serde_json::from_str(&gateway_json()).expect("a future algorithm does not break parsing");
    let algs: Vec<ManifestSigAlg> = envelope.signatures.iter().map(|s| s.alg).collect();
    assert_eq!(algs, vec![ManifestSigAlg::Ed25519, ManifestSigAlg::Unknown]);
}
