//! Skill feedback contracts shared across ingestion, marketplace, evaluators
//! and clients.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod inventory;
pub mod receipts;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use systemprompt_identifiers::HostId;

use crate::bridge::host::{HostAppKind, HostKind, HostProduct};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum EvaluatorClient {
    ClaudeCode,
    OpenCode,
    Codex,
    Hermes,
    ClaudeDesktop,
    Harness,
}

impl EvaluatorClient {
    pub const ALL: [Self; 6] = [
        Self::ClaudeCode,
        Self::OpenCode,
        Self::Codex,
        Self::Hermes,
        Self::ClaudeDesktop,
        Self::Harness,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => HostKind::ClaudeCode.as_str(),
            Self::OpenCode => HostKind::OpenCode.as_str(),
            Self::Codex => HostKind::Codex.as_str(),
            Self::Hermes => HostKind::Hermes.as_str(),
            Self::ClaudeDesktop => HostKind::ClaudeDesktop.as_str(),
            Self::Harness => "harness",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|client| client.as_str() == value)
    }

    #[must_use]
    pub fn for_host(host: &HostId) -> Option<Self> {
        HostKind::from_id(host)
            .map_or_else(|| Self::parse(host.as_str()), |kind| Some(Self::from(kind)))
    }

    #[must_use]
    pub fn accepts(self, host: &HostId) -> bool {
        Self::for_host(host) == Some(self)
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
