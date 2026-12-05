//! Skill feedback contracts shared across ingestion, marketplace, evaluators
//! and clients.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod inventory;
pub mod receipts;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use systemprompt_identifiers::HostId;

use crate::bridge::host::{HostAppKind, HostCatalog, HostKind, HostProduct, SkillLayout};

/// The client an installation plan, receipt or session binding is for.
///
/// The named variants are the bridge-configured products; `Host` is a host
/// that configures itself, named by its id, which an instance serves only
/// when its catalog declares it. The wire form is one string: the kebab-case
/// product name for a named variant and the host id for `Host`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvaluatorClient {
    ClaudeCode,
    OpenCode,
    Codex,
    Hermes,
    ClaudeDesktop,
    Host(HostId),
}

impl EvaluatorClient {
    pub const ALL: [Self; 5] = [
        Self::ClaudeCode,
        Self::OpenCode,
        Self::Codex,
        Self::Hermes,
        Self::ClaudeDesktop,
    ];

    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::ClaudeCode => HostKind::ClaudeCode.as_str(),
            Self::OpenCode => HostKind::OpenCode.as_str(),
            Self::Codex => HostKind::Codex.as_str(),
            Self::Hermes => HostKind::Hermes.as_str(),
            Self::ClaudeDesktop => HostKind::ClaudeDesktop.as_str(),
            Self::Host(id) => id.as_str(),
        }
    }

    #[must_use]
    pub fn wire_name(&self) -> &str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::OpenCode => "open-code",
            Self::Codex => "codex",
            Self::Hermes => "hermes",
            Self::ClaudeDesktop => "claude-desktop",
            Self::Host(id) => id.as_str(),
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|client| client.as_str() == value)
            .or_else(|| Self::host_owned(value))
    }

    #[must_use]
    pub fn from_wire(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|client| client.wire_name() == value)
            .or_else(|| Self::host_owned(value))
    }

    #[must_use]
    pub fn for_host(host: &HostId) -> Option<Self> {
        HostKind::from_id(host).map_or_else(
            || Self::host_owned(host.as_str()),
            |kind| Some(Self::from(kind)),
        )
    }

    #[must_use]
    pub fn accepts(&self, host: &HostId) -> bool {
        Self::for_host(host).as_ref() == Some(self)
    }

    #[must_use]
    pub fn skill_layout(&self, catalog: &HostCatalog) -> Option<SkillLayout> {
        match self {
            Self::ClaudeCode => Some(HostKind::ClaudeCode.skill_layout()),
            Self::OpenCode => Some(HostKind::OpenCode.skill_layout()),
            Self::Codex => Some(HostKind::Codex.skill_layout()),
            Self::Hermes => Some(HostKind::Hermes.skill_layout()),
            Self::ClaudeDesktop => Some(HostKind::ClaudeDesktop.skill_layout()),
            Self::Host(id) => catalog.get(id).map(|descriptor| descriptor.skill_layout),
        }
    }

    fn host_owned(value: &str) -> Option<Self> {
        let id = HostId::try_new(value).ok()?;
        (HostKind::from_id(&id).is_none() && !HostCatalog::is_reserved(&id))
            .then_some(Self::Host(id))
    }
}

impl Serialize for EvaluatorClient {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
    }
}

impl<'de> Deserialize<'de> for EvaluatorClient {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::from_wire(&raw)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown evaluator client: {raw}")))
    }
}

impl schemars::JsonSchema for EvaluatorClient {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "EvaluatorClient".into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string" })
    }
}

impl From<HostKind> for EvaluatorClient {
    fn from(host: HostKind) -> Self {
        match host.product() {
            HostProduct::Claude => match host.kind() {
                HostAppKind::DesktopApp => Self::ClaudeDesktop,
                HostAppKind::CliTool => Self::ClaudeCode,
            },
            HostProduct::Codex => Self::Codex,
            HostProduct::OpenCode => Self::OpenCode,
            HostProduct::Hermes => Self::Hermes,
        }
    }
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[cfg_attr(feature = "sqlx", derive(sqlx::Type), sqlx(transparent))]
#[serde(try_from = "String", into = "String")]
pub struct ContentDigest(String);

impl ContentDigest {
    pub fn of(bytes: &[u8]) -> Self {
        Self(hex::encode(Sha256::digest(bytes)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ContentDigest {
    type Error = FeedbackContractError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(FeedbackContractError::InvalidDigest);
        }
        Ok(Self(value))
    }
}

impl From<ContentDigest> for String {
    fn from(value: ContentDigest) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FeedbackContractError {
    #[error("Expected a lowercase SHA-256 digest")]
    InvalidDigest,
    #[error("Invalid relative path")]
    InvalidPath,
    #[error("Verification manifest is incomplete or inconsistent")]
    IncompleteManifest,
    #[error("Input exceeds contract bounds")]
    Bounds,
}

pub fn validate_relative_path(path: &str) -> Result<(), FeedbackContractError> {
    if path.is_empty()
        || path.len() > 4096
        || path.contains(['\\', ':', '\0'])
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(FeedbackContractError::InvalidPath);
    }
    Ok(())
}
