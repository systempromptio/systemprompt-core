//! The validated name of a session's branch.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use systemprompt_identifiers::engine::SessionId;

use super::error::IsolationError;

/// A local branch name git accepts: non-empty, made of letters, digits and
/// `/ _ . -`, not starting with `-` or `/`, with no `..`, `//`, trailing
/// `/` or `.lock` ending.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BranchName(String);

impl BranchName {
    pub fn parse(name: &str) -> Result<Self, IsolationError> {
        let invalid = |reason: &'static str| IsolationError::InvalidBranch {
            name: name.to_owned(),
            reason,
        };
        if name.is_empty() {
            return Err(invalid("it is empty"));
        }
        if name.starts_with('-') || name.starts_with('/') || name.ends_with('/') {
            return Err(invalid("it starts with '-' or '/', or ends with '/'"));
        }
        if name.contains("..") || name.contains("//") || name.ends_with(".lock") {
            return Err(invalid("it contains '..' or '//', or ends with '.lock'"));
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '.' | '-'))
        {
            return Err(invalid(
                "it has a character other than letters, digits and / _ . -",
            ));
        }
        Ok(Self(name.to_owned()))
    }

    /// The branch a session gets when none is named: `session/<session id>`.
    pub fn for_session(session: &SessionId) -> Result<Self, IsolationError> {
        Self::parse(&format!("session/{session}"))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BranchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
