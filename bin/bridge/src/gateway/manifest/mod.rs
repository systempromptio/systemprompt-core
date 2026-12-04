//! Verification and decoding of signed gateway manifest envelopes.
//!
//! The gateway serves a [`SignedManifestEnvelope`] whose `payload` is the
//! exact canonical string it signed. Verification runs over those raw bytes
//! before any deserialisation, so manifest fields this bridge does not know
//! about can never break the signature — schema compatibility is negotiated
//! separately via `min_schema_version`.
//!
//! Only the envelope's `signatures` list is read. Every Ed25519 entry under
//! the pinned key's id must verify, at least one must exist, and entries under
//! another algorithm or key id are ignored.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};

pub use systemprompt_models::bridge::manifest::{
    AgentEntry, ArtifactEntry, EnvelopeSignature, HookEntry, MANIFEST_INLINE_SCHEMA_VERSION,
    MANIFEST_SCHEMA_HEADER, MANIFEST_SCHEMA_VERSION, ManagedMcpServer, ManifestClaudeCode,
    ManifestMarketplace, ManifestSigAlg, PinnedSignatureError, PluginEntry, PluginFile, RuleEntry,
    SignedManifest, SignedManifestEnvelope, SkillEntry, SkillSource, UserInfo,
    bridge_version_is_supported, key_id_for_pubkey, pinned_ed25519_signatures,
};
pub use systemprompt_models::bridge::manifest_version::ManifestVersion;
pub use systemprompt_models::bridge::update_policy::AutoUpdatePolicy;
pub use systemprompt_models::plugin::PluginComponentRef;

pub use systemprompt_identifiers::{AgentId, AgentName, ApiKeyId, TenantId, UserId, ValidatedUrl};

mod builder;
mod window;

pub use super::manifest_hosts::{
    enables_host, skill_targets_host, skill_targets_product, unknown_skill_hosts,
};
pub use builder::SignedManifestBuilder;
pub use window::{WindowVerdict, check_release_window, judge as judge_release_window};

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("pubkey base64 decode: {0}")]
    PubkeyBase64(base64::DecodeError),
    #[error("pubkey must be 32 bytes (ed25519), got {0}")]
    PubkeyLength(usize),
    #[error("pubkey length mismatch")]
    PubkeyLengthMismatch,
    #[error("pubkey parse: {0}")]
    PubkeyParse(ed25519_dalek::SignatureError),
    #[error("signature base64 decode: {0}")]
    SignatureBase64(base64::DecodeError),
    #[error("signature must be 64 bytes (ed25519), got {0}")]
    SignatureLength(usize),
    #[error("signature length mismatch")]
    SignatureLengthMismatch,
    #[error("signature verification failed: {0}")]
    Verify(ed25519_dalek::SignatureError),
    #[error(
        "manifest carries no signature list; the gateway predates multi-signature manifests and \
         must be upgraded"
    )]
    NoSignatures,
    #[error("manifest carries no ed25519 signature from the pinned key {key_id}")]
    MissingPinnedSignature { key_id: String },
    #[error("manifest payload parse: {0}")]
    PayloadParse(serde_json::Error),
    #[error(
        "manifest requires schema {required} but this bridge supports up to {supported}; \
         upgrade the bridge"
    )]
    SchemaTooNew { required: u32, supported: u32 },
    #[error("bridge {local} is older than the {required} this gateway requires")]
    BridgeTooOld { local: String, required: String },
    #[error("bridge release {local} is below {min}, the oldest release this instance admits")]
    BridgeBelowWindow { local: String, min: String },
    #[error("bridge release {local} is above {max}, the newest release this instance admits")]
    BridgeAboveWindow { local: String, max: String },
    #[error("bridge release version {local} is not semver: {source}")]
    LocalVersion {
        local: String,
        #[source]
        source: semver::Error,
    },
}

pub fn verify_envelope(
    envelope: &SignedManifestEnvelope,
    pubkey_b64: &str,
) -> Result<(), ManifestError> {
    let pubkey_bytes = base64::engine::general_purpose::STANDARD
        .decode(pubkey_b64.trim())
        .map_err(ManifestError::PubkeyBase64)?;
    if pubkey_bytes.len() != 32 {
        return Err(ManifestError::PubkeyLength(pubkey_bytes.len()));
    }
    let arr: [u8; 32] = pubkey_bytes
        .as_slice()
        .try_into()
        .map_err(|_len| ManifestError::PubkeyLengthMismatch)?;
    let key = VerifyingKey::from_bytes(&arr).map_err(ManifestError::PubkeyParse)?;

    let pinned =
        pinned_ed25519_signatures(&envelope.signatures, pubkey_b64.trim()).map_err(|refusal| {
            match refusal {
                PinnedSignatureError::NoSignatures => ManifestError::NoSignatures,
                PinnedSignatureError::MissingPinned { key_id } => {
                    ManifestError::MissingPinnedSignature { key_id }
                },
            }
        })?;
    for entry in pinned {
        verify_ed25519(&key, envelope.payload.as_bytes(), &entry.sig_b64)?;
    }
    Ok(())
}

fn verify_ed25519(key: &VerifyingKey, payload: &[u8], sig_b64: &str) -> Result<(), ManifestError> {
    let sig_bytes = base64::engine::general_purpose::STANDARD
        .decode(sig_b64.trim())
        .map_err(ManifestError::SignatureBase64)?;
    if sig_bytes.len() != 64 {
        return Err(ManifestError::SignatureLength(sig_bytes.len()));
    }
    let sig_arr: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_len| ManifestError::SignatureLengthMismatch)?;
    let signature = Signature::from_bytes(&sig_arr);

    key.verify_strict(payload, &signature)
        .map_err(ManifestError::Verify)
}

pub fn decode_payload(envelope: &SignedManifestEnvelope) -> Result<SignedManifest, ManifestError> {
    #[derive(serde::Deserialize)]
    struct VersionProbe {
        #[serde(default)]
        min_schema_version: Option<u32>,
        #[serde(default)]
        min_bridge_version: Option<String>,
    }
    let local = crate::brand::COMPAT_VERSION;
    if let Ok(probe) = serde_json::from_str::<VersionProbe>(&envelope.payload) {
        if let Some(required) = probe.min_schema_version
            && required > MANIFEST_SCHEMA_VERSION
        {
            return Err(ManifestError::SchemaTooNew {
                required,
                supported: MANIFEST_SCHEMA_VERSION,
            });
        }
        if let Some(required) = probe.min_bridge_version.as_deref()
            && !semver::Version::parse(required)
                .is_ok_and(|floor| bridge_version_is_supported(local, &floor))
        {
            return Err(ManifestError::BridgeTooOld {
                local: local.to_owned(),
                required: required.to_owned(),
            });
        }
    }
    serde_json::from_str(&envelope.payload).map_err(ManifestError::PayloadParse)
}
