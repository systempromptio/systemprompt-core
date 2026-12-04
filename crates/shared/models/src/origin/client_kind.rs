//! [`ClientKind`], the client that produced an AI request.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use systemprompt_identifiers::HostId;

use super::OriginParseError;
use crate::bridge::host::{HostKind, HostProduct};

/// The client that produced an AI request.
///
/// The named variants are the bridge-owned products; `Host` is a host that
/// configures itself, named by its id. `Other` is a real HTTP caller the
/// gateway could not name (a raw SDK, curl, a chat UI); its evidence row
/// still records what it presented. `Internal` is a request the server made
/// for itself with no HTTP ingress. `Unknown` exists only for rows written
/// before attribution was recorded and for an old binary inserting during a
/// deploy window; live code never constructs it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClientKind {
    ClaudeCode,
    ClaudeDesktop,
    Codex,
    OpenCode,
    Hermes,
    Host(HostId),
    Pi,
    Other,
    Internal,
    Unknown,
}

impl ClientKind {
    pub const FIXED: [Self; 9] = [
        Self::ClaudeCode,
        Self::ClaudeDesktop,
        Self::Codex,
        Self::OpenCode,
        Self::Hermes,
        Self::Pi,
        Self::Other,
        Self::Internal,
        Self::Unknown,
    ];

    // Why: the vocabulary a client may declare excludes the two server-only
    // values; `other` is declarable so a client can say "nothing you know".
    // A host-owned host is declarable when the instance's catalog names it.
    pub const DECLARABLE: [Self; 7] = [
        Self::ClaudeCode,
        Self::ClaudeDesktop,
        Self::Codex,
        Self::OpenCode,
        Self::Hermes,
        Self::Pi,
        Self::Other,
    ];

    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::ClaudeDesktop => "claude-desktop",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Hermes => "hermes",
            Self::Host(id) => id.as_str(),
            Self::Pi => "pi",
            Self::Other => "other",
            Self::Internal => "internal",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::ClaudeDesktop => "Claude Desktop",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode",
            Self::Hermes => "Hermes",
            Self::Host(id) => id.as_str(),
            Self::Pi => "Pi",
            Self::Other => "API client",
            Self::Internal => "Internal",
            Self::Unknown => "Unknown",
        }
    }

    pub fn parse(value: &str) -> Result<Self, OriginParseError> {
        if let Some(fixed) = Self::FIXED.into_iter().find(|kind| kind.as_str() == value) {
            return Ok(fixed);
        }
        if let Ok(id) = HostId::try_new(value) {
            return Ok(Self::Host(id));
        }
        Err(OriginParseError::ClientKind {
            value: value.to_owned(),
        })
    }

    #[must_use]
    pub fn for_host(id: &HostId) -> Self {
        HostKind::from_id(id).map_or_else(|| Self::Host(id.clone()), Self::from)
    }

    pub fn hosts(&self) -> impl Iterator<Item = HostKind> + '_ {
        HostKind::ALL
            .into_iter()
            .filter(move |host| Self::from(*host) == *self)
    }

    #[must_use]
    pub const fn product(&self) -> Option<HostProduct> {
        match self {
            Self::ClaudeCode | Self::ClaudeDesktop => Some(HostProduct::Claude),
            Self::Codex => Some(HostProduct::Codex),
            Self::OpenCode => Some(HostProduct::OpenCode),
            Self::Hermes => Some(HostProduct::Hermes),
            Self::Host(_) | Self::Pi | Self::Other | Self::Internal | Self::Unknown => None,
        }
    }

    // Why: only the exact, lower-cased first product token is consulted —
    // `contains` would let any client name a harness by mentioning it.
    #[must_use]
    pub fn from_ua_product(product: &str) -> Option<Self> {
        match product {
            "claude-cli" | "claude-code" => Some(Self::ClaudeCode),
            "claude-desktop" => Some(Self::ClaudeDesktop),
            "codex_cli_rs" => Some(Self::Codex),
            "opencode" => Some(Self::OpenCode),
            "hermes-agent" => Some(Self::Hermes),
            _ => None,
        }
    }

    // Why: Claude Desktop runs the Claude Code runtime, so its requests wear
    // the `claude-cli` User-Agent and the CLI's metadata grammar; a signal
    // naming either packaging of the Claude product is agreement, not a
    // conflict.
    #[must_use]
    pub fn same_runtime(&self, other: &Self) -> bool {
        self == other
            || matches!(
                (self.product(), other.product()),
                (Some(HostProduct::Claude), Some(HostProduct::Claude))
            )
    }
}

impl Serialize for ClientKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ClientKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}
