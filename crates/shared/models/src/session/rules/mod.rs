//! Permission rules as plain data.
//!
//! What a rule decides and the `(permission, pattern, action)` triple, with
//! the wildcard match a rule is read by. The ruleset, its layers and the
//! settings it is parsed from stay in `systemprompt_engine::config`, which
//! re-exports these at their old paths.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod platform;
mod wildcard;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use wildcard::wildcard;

/// What a matching rule decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Allow,
    Ask,
    Deny,
}

impl Action {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "allow" => Some(Self::Allow),
            "ask" => Some(Self::Ask),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One rule: for tool permission `permission` and subject `pattern` (a path, a
/// command line, a URL), do `action`.
///
/// Both fields are wildcard patterns: `*` matches any run of characters, `?`
/// one character, and a trailing `" *"` also matches nothing, so `"git *"`
/// covers `"git"` as well as `"git status"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rule {
    pub permission: String,
    pub pattern: String,
    pub action: Action,
}

impl Rule {
    pub fn new(permission: impl Into<String>, pattern: impl Into<String>, action: Action) -> Self {
        Self {
            permission: permission.into(),
            pattern: pattern.into(),
            action,
        }
    }

    pub fn matches(&self, permission: &str, pattern: &str) -> bool {
        wildcard(&self.permission, permission) && wildcard(&self.pattern, pattern)
    }
}
