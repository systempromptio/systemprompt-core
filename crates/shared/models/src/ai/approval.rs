//! Whether a session's tool calls the rules would put to the user ask first or
//! go ahead.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How a session answers a tool call its rules would ask about.
///
/// `Ask` puts the call to the user, as the rules say; `Allow` lets it go
/// ahead without asking. A rule that denies still denies, and the Governor and
/// the reviewers still judge every call, whichever the stance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStance {
    #[default]
    Ask,
    Allow,
}

impl ApprovalStance {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "ask" => Some(Self::Ask),
            "allow" => Some(Self::Allow),
            _ => None,
        }
    }

    #[must_use]
    pub const fn asks(self) -> bool {
        matches!(self, Self::Ask)
    }
}
