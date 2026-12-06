//! Signed manifest wire format.
//!
//! `GET /v1/bridge/manifest` returns a [`SignedManifestEnvelope`]: the
//! JCS-canonical serialization of a [`SignedManifest`] carried verbatim as
//! `payload`, plus detached signatures over those exact bytes, each naming
//! its algorithm and key id ([`EnvelopeSignature`]). The bridge verifies the
//! signature of its pinned key against the raw `payload` string *before*
//! deserialising it, so fields added to [`SignedManifest`] in newer gateways
//! never invalidate the signature on older bridges — unknown fields are
//! simply ignored at parse time. Semantic breaks that an older bridge cannot
//! safely ignore are declared by raising `min_schema_version` above
//! [`MANIFEST_SCHEMA_VERSION`] of the consuming bridge, which then refuses
//! with an upgrade message instead of a signature error.
//!
//! Every host field is keyed by [`HostId`]. A bridge released before host
//! ids were open parses them against a closed vocabulary, so a manifest
//! naming a host that bridge does not know fails its parse.
//! [`manifest_min_bridge_version`] therefore requires, for each named host,
//! the first bridge able to parse it (the descriptor's
//! [`HostDescriptor::min_bridge_version`]), which turns that parse failure
//! into the same upgrade-required refusal.
//!
//! `host_extensions` maps a host id to the extension ids the instance
//! enables for that host (a client compiled with optional feature extensions
//! turns on only those named; an absent host or an empty map enables none).
//! An extension is additive capability only: nothing that restricts or
//! enforces may be expressed as one, because a reader that does not see the
//! id runs without it. Each id is a kebab-case [`ExtensionId`] slug, so a
//! malformed one fails the read. The field is skipped when empty, so a manifest
//! that enables no extension serialises, and is signed, byte for byte as before
//! the field existed.
//!
//! `members` is the phone member policy the instance signs for its apps.
//! It is skipped when absent, so a manifest without one serialises, and is
//! signed, byte for byte as before the field existed.
//!
//! Signature verification lives in the bridge crate
//! (`bin/bridge/src/gateway/manifest/mod.rs`) and signing in the gateway;
//! both pull in `ed25519-dalek`, which is not an appropriate dependency for
//! this foundation crate. The key id rule both sides share,
//! [`key_id_for_pubkey`], lives here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod entries;
mod external;
mod managed_mcp;
mod members;
mod opencode;
mod signature;
/// Platform-owned `SKILL.md` frontmatter keys and the passthrough renderer.
pub mod skill_frontmatter;

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::bridge::host::{HostCatalog, HostDescriptor, HostKind};
pub use crate::bridge::ids::ManifestSignature;
use crate::bridge::manifest_version::ManifestVersion;
use crate::bridge::update_policy::AutoUpdatePolicy;
use systemprompt_identifiers::{
    ApiKeyId, ExtensionId, HostId, MarketplaceId, PluginId, TenantId, UserId,
};

pub use entries::{
    AgentEntry, ArtifactEntry, HookEntry, ManagedPublicationRef, PluginEntry, PluginFile,
    RuleEntry, SkillEntry, SkillSource,
};
pub use external::{
    ExternalPluginSkills, ManifestExternalMarketplace, ManifestExternalMarketplaceSource,
    ManifestExternalPlugin, ManifestExternalPluginSource,
};
pub use managed_mcp::ManagedMcpServer;
pub use members::{FeatureRule, MemberPolicyError, PhoneMemberPolicy, phone_features};
pub use opencode::{ManifestOpenCode, OPENCODE_V2_MIN_BRIDGE, ThemeMode, ThemeRef};
pub use signature::{
    EnvelopeSignature, ManifestSigAlg, PinnedSignatureError, key_id_for_pubkey,
    pinned_ed25519_signatures,
};

pub const MANIFEST_SCHEMA_VERSION: u32 = 2;

pub const MANIFEST_INLINE_SCHEMA_VERSION: u32 = 1;

pub const MANIFEST_SCHEMA_HEADER: &str = systemprompt_identifiers::headers::BRIDGE_MANIFEST_SCHEMA;

#[must_use]
pub const fn min_bridge_version() -> semver::Version {
    semver::Version::new(0, 28, 0)
}

// Why: a 0.62 bridge parses `external_marketplaces[].source` strictly, so a
// source carrying `ref` fails its manifest parse; requiring 0.63 turns that
// into the bridge's upgrade-required refusal.
pub const EXTERNAL_MARKETPLACE_REF_MIN_BRIDGE: semver::Version = semver::Version::new(0, 63, 0);

#[must_use]
pub fn manifest_min_bridge_version<'a>(
    marketplaces: &[ManifestMarketplace],
    catalog: &HostCatalog,
    named_hosts: impl IntoIterator<Item = &'a HostId>,
) -> semver::Version {
    let floor = min_bridge_version();
    let carries_ref = marketplaces
        .iter()
        .flat_map(|marketplace| &marketplace.external_marketplaces)
        .any(|external| external.source.reference.is_some());
    let carries_opencode = marketplaces
        .iter()
        .any(|marketplace| marketplace.opencode.is_some());
    let mut required = floor;
    if carries_ref {
        required = required.max(EXTERNAL_MARKETPLACE_REF_MIN_BRIDGE);
    }
    if carries_opencode {
        required = required.max(OPENCODE_V2_MIN_BRIDGE);
    }
    named_hosts
        .into_iter()
        .filter_map(|host| catalog.get(host))
        .filter_map(|descriptor: &HostDescriptor| descriptor.min_bridge_version.clone())
        .fold(required, Ord::max)
}

#[must_use]
pub fn bridge_version_is_supported(reported: &str, floor: &semver::Version) -> bool {
    // Why: a version that cannot be parsed cannot be shown to meet the
    // floor, so it is refused rather than admitted.
    semver::Version::parse(reported).is_ok_and(|reported| reported >= *floor)
}

/// The signed manifest as served: the canonical `payload` and the
/// signatures over its bytes.
///
/// `signatures` is the list a verifier reads; every entry names its
/// algorithm and key id, and the gateway emits an Ed25519 entry under its
/// manifest key. `signature` carries the same Ed25519 signature bytes as that
/// entry, as a compatibility carrier for installed bridges that read only
/// `signature`. It is deleted once the gateway's minimum supported bridge
/// version is at or above the first bridge release that reads `signatures`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedManifestEnvelope {
    pub payload: String,
    pub signature: ManifestSignature,
    #[serde(default)]
    pub signatures: Vec<EnvelopeSignature>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedManifest {
    #[serde(default)]
    pub min_schema_version: u32,
    #[serde(default)]
    pub min_bridge_version: Option<semver::Version>,
    pub manifest_version: ManifestVersion,
    pub issued_at: DateTime<Utc>,
    pub not_before: DateTime<Utc>,
    pub user_id: UserId,
    pub tenant_id: Option<TenantId>,
    #[serde(default)]
    pub user: Option<UserInfo>,
    pub plugins: Vec<PluginEntry>,
    #[serde(default)]
    pub skills: Vec<SkillEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RuleEntry>,
    #[serde(default)]
    pub agents: Vec<AgentEntry>,
    #[serde(default)]
    pub hooks: Vec<HookEntry>,
    pub managed_mcp_servers: Vec<ManagedMcpServer>,
    pub revocations: Vec<ApiKeyId>,
    #[serde(default)]
    pub enabled_hosts: Vec<HostId>,
    #[serde(default)]
    pub host_model_protocols: BTreeMap<HostId, Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "systemprompt_identifiers::extension::slug::deserialize_map"
    )]
    pub host_extensions: BTreeMap<HostId, Vec<ExtensionId>>,
    #[serde(default)]
    pub artifacts: Vec<ArtifactEntry>,
    #[serde(default)]
    pub allow_claude_ai_connectors: bool,
    #[serde(
        default,
        skip_serializing_if = "crate::bridge::desktop_policy::DesktopPolicy::is_empty"
    )]
    pub desktop_policy: crate::bridge::desktop_policy::DesktopPolicy,
    #[serde(default)]
    pub auto_update: AutoUpdatePolicy,
    #[serde(default)]
    pub allow_user_disable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branding: Option<crate::bridge::instance::InstanceBranding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bridge_versions: Option<crate::bridge::instance::BridgeVersionWindow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marketplaces: Vec<ManifestMarketplace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<PhoneMemberPolicy>,
}

impl SignedManifest {
    #[must_use]
    pub fn bridge_enabled_hosts(&self) -> Vec<HostKind> {
        self.enabled_hosts
            .iter()
            .filter_map(HostKind::from_id)
            .collect()
    }

    #[must_use]
    pub fn bridge_host_model_protocols(&self) -> BTreeMap<HostKind, Vec<String>> {
        self.host_model_protocols
            .iter()
            .filter_map(|(host, protocols)| {
                HostKind::from_id(host).map(|kind| (kind, protocols.clone()))
            })
            .collect()
    }
}

/// An enabled marketplace and the manifest plugins it carries, after the
/// per-user filter: `plugin_ids` never names a plugin absent from `plugins`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestMarketplace {
    pub id: MarketplaceId,
    pub name: String,
    pub plugin_ids: Vec<PluginId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_cross_marketplace_dependencies_on: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_marketplaces: Vec<ManifestExternalMarketplace>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_plugins: Vec<ManifestExternalPlugin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_code: Option<ManifestClaudeCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode: Option<ManifestOpenCode>,
}

/// The Claude Code client settings a marketplace asks the bridge to write.
///
/// Tolerant of unknown keys, unlike the kit-side
/// `ClaudeCodeMarketplaceConfig` (services manifest),
/// so a bridge ignores a setting a newer gateway adds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestClaudeCode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_listing_budget_chars: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: UserId,
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub roles: Vec<String>,
}
