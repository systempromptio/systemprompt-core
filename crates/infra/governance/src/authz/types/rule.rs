//! Access-control rule and entity row types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::RuleId;

use super::{Access, EntityKind, RuleType};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::FromRow)]
pub struct AccessRule {
    pub id: RuleId,
    pub rule_type: RuleType,
    pub rule_value: String,
    pub access: Access,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justification: Option<String>,
}

/// One `access_control_rules` row with the entity it names and its
/// provenance: the `source` that last wrote it and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleRecord {
    pub kind: EntityKind,
    pub entity_id: String,
    pub rule: AccessRule,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One grant a console write sets on an entity.
#[derive(Debug, Clone)]
pub struct RuleGrant<'a> {
    pub rule_type: RuleType,
    pub rule_value: &'a str,
    pub access: Access,
    pub justification: Option<&'a str>,
}

/// One row from `access_control_entities`.
///
/// The `source` provenance string identifies which loader pass first
/// registered the entity: `"profile:<name>"`, `"roles.yaml"`, or
/// `"bootstrap:*"` for rows promoted from older schemas by a migration.
///
/// A `None` lookup result means the entity is unknown to access control and
/// the resolver returns [`super::DenyReason::UnknownEntity`] rather
/// than the generic `NotAssigned`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityRow {
    pub kind: EntityKind,
    pub id: String,
    pub default_included: bool,
    pub source: String,
}
