//! Who a mention mark in a document body names.
//!
//! A mention mark stores its subject as one token, `user:<id>` or
//! `agent:<name>`, the same `user:` form a comment mention token links to;
//! the marked text is the display text (`@Ada`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::error::IdValidationError;
use systemprompt_identifiers::{AgentName, UserId};

const USER_PREFIX: &str = "user:";
const AGENT_PREFIX: &str = "agent:";

/// The person or agent a mention names.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MentionSubject {
    User { user_id: UserId },
    Agent { agent: AgentName },
}

/// A mention subject token that names neither a valid user nor a valid agent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a mention subject token: {token}")]
pub struct MentionSubjectError {
    pub token: String,
    #[source]
    pub source: Option<IdValidationError>,
}

impl MentionSubject {
    #[must_use]
    pub fn token(&self) -> String {
        match self {
            Self::User { user_id } => format!("{USER_PREFIX}{}", user_id.as_str()),
            Self::Agent { agent } => format!("{AGENT_PREFIX}{}", agent.as_str()),
        }
    }

    pub fn parse(token: &str) -> Result<Self, MentionSubjectError> {
        let refused = |source: Option<IdValidationError>| MentionSubjectError {
            token: token.to_owned(),
            source,
        };
        if let Some(id) = token.strip_prefix(USER_PREFIX) {
            if id.is_empty() || id.contains(char::is_whitespace) {
                return Err(refused(None));
            }
            return UserId::try_new(id)
                .map(|user_id| Self::User { user_id })
                .map_err(|error| refused(Some(error)));
        }
        let name = token
            .strip_prefix(AGENT_PREFIX)
            .ok_or_else(|| refused(None))?;
        AgentName::try_new(name)
            .map(|agent| Self::Agent { agent })
            .map_err(|error| refused(Some(error)))
    }
}

/// One mention mark of a document body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocumentMention {
    pub block_id: String,
    pub subject: MentionSubject,
    pub text: String,
}
