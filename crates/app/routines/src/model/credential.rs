//! A credential Cloud keeps for the user, by name, never its value.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

/// The kinds of credential the routine form saves, in the order it offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutineCredentialKind {
    GitToken,
    McpToken,
    McpUrl,
    Generic,
}

impl RoutineCredentialKind {
    pub const ALL: [Self; 4] = [Self::GitToken, Self::McpToken, Self::McpUrl, Self::Generic];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GitToken => "git_token",
            Self::McpToken => "mcp_token",
            Self::McpUrl => "mcp_url",
            Self::Generic => "generic",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }
}

/// A credential listed by name and type; `cloud` marks the one Cloud manages
/// itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineCredential {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub cloud: bool,
}
