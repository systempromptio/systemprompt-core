//! What a credential must be before Cloud is asked to keep it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

use super::SecretValue;
use crate::model::RoutineCredentialKind;

pub const LONGEST: usize = 4_096;
pub const SHORTEST: usize = 6;
pub const MANAGED_NAME: &str = "sp-gateway";
pub const MANAGED_TYPE: &str = "gateway_pat";

pub const fn lookup_of(kind: RoutineCredentialKind) -> &'static str {
    match kind {
        RoutineCredentialKind::GitToken => "credentials:git_token",
        RoutineCredentialKind::McpToken => "credentials:mcp_token",
        RoutineCredentialKind::McpUrl => "credentials:mcp_url",
        RoutineCredentialKind::Generic => "credentials:generic,git_token",
    }
}

/// Why a credential's name or value is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialProblem {
    NameEmpty,
    NameLong,
    NameStart,
    NameLetters,
    ValueEmpty,
    ValueLong,
    TokenSpaces,
    AddressShape,
    ValueShort,
}

impl CredentialProblem {
    pub const fn english(self) -> &'static str {
        match self {
            Self::NameEmpty => "Enter a name.",
            Self::NameLong => "At most 63 characters.",
            Self::NameStart => "Start with a letter or a digit.",
            Self::NameLetters => "Only letters, digits, dots, dashes and underscores.",
            Self::ValueEmpty => "Enter the secret value.",
            Self::ValueLong => "At most 4096 characters.",
            Self::TokenSpaces => "An MCP token has no spaces.",
            Self::AddressShape => "An MCP address is one https URL, with no spaces.",
            Self::ValueShort => "At least 6 characters.",
        }
    }
}

/// The form field a problem is shown on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CredentialField {
    Name,
    Value,
}

fn name_problem(text: &str) -> Option<CredentialProblem> {
    let mut letters = text.chars();
    let Some(first) = letters.next() else {
        return Some(CredentialProblem::NameEmpty);
    };
    if text.chars().count() > 63 {
        return Some(CredentialProblem::NameLong);
    }
    if !first.is_ascii_alphanumeric() {
        return Some(CredentialProblem::NameStart);
    }
    let allowed =
        |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '.' | '_' | '-');
    (!letters.all(allowed)).then_some(CredentialProblem::NameLetters)
}

fn value_problem(kind: RoutineCredentialKind, value: &str) -> Option<CredentialProblem> {
    let length = value.chars().count();
    if value.is_empty() {
        return Some(CredentialProblem::ValueEmpty);
    }
    if length > LONGEST {
        return Some(CredentialProblem::ValueLong);
    }
    match kind {
        RoutineCredentialKind::McpToken if value.chars().any(char::is_whitespace) => {
            Some(CredentialProblem::TokenSpaces)
        },
        RoutineCredentialKind::McpUrl => {
            let rest = value.strip_prefix("https://").unwrap_or_default();
            (rest.is_empty() || rest.chars().any(char::is_whitespace))
                .then_some(CredentialProblem::AddressShape)
        },
        RoutineCredentialKind::Generic if length < SHORTEST => Some(CredentialProblem::ValueShort),
        _ => None,
    }
}

pub fn credential_problems(
    kind: RoutineCredentialKind,
    name: &str,
    value: &SecretValue,
) -> BTreeMap<CredentialField, CredentialProblem> {
    let mut found = BTreeMap::new();
    if let Some(problem) = name_problem(name) {
        found.insert(CredentialField::Name, problem);
    }
    if let Some(problem) = value_problem(kind, value.expose()) {
        found.insert(CredentialField::Value, problem);
    }
    found
}

/// A credential's name: a letter or digit, then up to 62 letters, digits, dots,
/// dashes or underscores.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct CredentialName(String);

impl CredentialName {
    pub fn try_new(value: impl Into<String>) -> Result<Self, CredentialProblem> {
        let value = value.into();
        name_problem(&value).map_or(Ok(Self(value)), Err)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_managed(&self) -> bool {
        self.0 == MANAGED_NAME
    }
}

impl fmt::Display for CredentialName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for CredentialName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::try_new(value).map_err(|problem| serde::de::Error::custom(problem.english()))
    }
}
