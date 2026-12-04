//! One transaction over a sync's whole write set, and the conditional
//! retirement of an entity nothing references.
//!
//! A declarative sync (the admin console's `rules.yaml` apply) computes its
//! drift first and then hands every write it decided on to
//! [`AccessControlRepository::apply_entity_changes`]: entity upserts, rule
//! upserts, rule corrections, rule deletions, justification clears and
//! entity retirements commit together or not at all. Per-person (`user`)
//! rules are never deleted through this path.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use systemprompt_identifiers::RuleId;

use super::AccessControlRepository;
use crate::authz::error::AuthzResult;
use crate::authz::types::{Access, EntityKind, RuleType};

/// An `access_control_entities` row written as given: an existing row has its
/// `default_included` and `source` overwritten.
#[derive(Debug, Clone)]
pub struct EntityUpsert<'a> {
    pub kind: EntityKind,
    pub entity_id: &'a str,
    pub default_included: bool,
    pub source: &'a str,
}

/// An `access_control_rules` row keyed by entity, rule type and value.
///
/// An existing row takes `access`, `justification` (including `None`) and
/// `source` exactly as given, and `valid_until` too: `None` makes the row
/// open-ended again.
#[derive(Debug, Clone)]
pub struct RuleUpsert<'a> {
    pub kind: EntityKind,
    pub entity_id: &'a str,
    pub rule_type: RuleType,
    pub rule_value: &'a str,
    pub access: Access,
    pub justification: Option<&'a str>,
    pub source: &'a str,
    pub valid_until: Option<DateTime<Utc>>,
}

/// A correction of an existing rule row, by id; `valid_until` is written as
/// given.
#[derive(Debug, Clone)]
pub struct RuleCorrection<'a> {
    pub rule_id: &'a RuleId,
    pub access: Access,
    pub justification: Option<&'a str>,
    pub source: &'a str,
    pub valid_until: Option<DateTime<Utc>>,
}

/// An entity deleted only when its `source` matches and no rule names it.
#[derive(Debug, Clone)]
pub struct EntityRetirement<'a> {
    pub kind: EntityKind,
    pub entity_id: &'a str,
    pub source: &'a str,
}

/// Every write of one sync, applied in field order inside one transaction.
#[derive(Debug, Clone, Default)]
pub struct EntityChanges<'a> {
    pub entity_upserts: Vec<EntityUpsert<'a>>,
    pub rule_upserts: Vec<RuleUpsert<'a>>,
    pub rule_corrections: Vec<RuleCorrection<'a>>,
    pub rule_deletions: Vec<RuleId>,
    pub justification_clears: Vec<RuleId>,
    pub entity_retirements: Vec<EntityRetirement<'a>>,
}

/// What [`AccessControlRepository::apply_entity_changes`] wrote.
/// `upserted_rule_ids` is parallel to `EntityChanges::rule_upserts`: the id
/// of the row each upsert landed on, new or existing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntityChangesOutcome {
    pub entities_upserted: usize,
    pub upserted_rule_ids: Vec<RuleId>,
    pub rules_corrected: usize,
    pub rules_deleted: usize,
    pub justifications_cleared: usize,
    pub entities_retired: usize,
}

impl AccessControlRepository {
    pub async fn apply_entity_changes(
        &self,
        changes: &EntityChanges<'_>,
    ) -> AuthzResult<EntityChangesOutcome> {
        let mut tx = self.write_pool.begin().await?;
        let mut outcome = EntityChangesOutcome::default();
        for entity in &changes.entity_upserts {
            upsert_entity_on(&mut tx, entity).await?;
            outcome.entities_upserted += 1;
        }
        for rule in &changes.rule_upserts {
            outcome
                .upserted_rule_ids
                .push(upsert_rule_on(&mut tx, rule).await?);
        }
        for correction in &changes.rule_corrections {
            outcome.rules_corrected += correct_rule_on(&mut tx, correction).await?;
        }
        outcome.rules_deleted = delete_rules_on(&mut tx, &changes.rule_deletions).await?;
        outcome.justifications_cleared =
            clear_justifications_on(&mut tx, &changes.justification_clears).await?;
        for retirement in &changes.entity_retirements {
            if delete_unruled_on(&mut tx, retirement).await? {
                outcome.entities_retired += 1;
            }
        }
        tx.commit().await?;
        Ok(outcome)
    }

    pub async fn delete_entity_if_unruled(
        &self,
        kind: EntityKind,
        entity_id: &str,
        source: &str,
    ) -> AuthzResult<bool> {
        let mut conn = self.write_pool.acquire().await?;
        delete_unruled_on(
            &mut conn,
            &EntityRetirement {
                kind,
                entity_id,
                source,
            },
        )
        .await
    }
}

fn count(rows: u64) -> usize {
    usize::try_from(rows).unwrap_or(usize::MAX)
}

async fn upsert_entity_on(conn: &mut PgConnection, entity: &EntityUpsert<'_>) -> AuthzResult<()> {
    sqlx::query!(
        r#"
        INSERT INTO access_control_entities (entity_type, entity_id, default_included, source)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (entity_type, entity_id) DO UPDATE
        SET default_included = EXCLUDED.default_included,
            source = EXCLUDED.source,
            updated_at = NOW()
        "#,
        entity.kind.as_str(),
        entity.entity_id,
        entity.default_included,
        entity.source,
    )
    .execute(conn)
    .await?;
    Ok(())
}

async fn upsert_rule_on(conn: &mut PgConnection, rule: &RuleUpsert<'_>) -> AuthzResult<RuleId> {
    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO access_control_rules
            (id, entity_type, entity_id, rule_type, rule_value, access, justification, source,
             valid_until)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        ON CONFLICT (entity_type, entity_id, rule_type, rule_value) DO UPDATE
        SET access = EXCLUDED.access,
            justification = EXCLUDED.justification,
            source = EXCLUDED.source,
            valid_until = EXCLUDED.valid_until,
            updated_at = NOW()
        RETURNING id
        "#,
        RuleId::generate() as _,
        rule.kind.as_str(),
        rule.entity_id,
        rule.rule_type.to_string(),
        rule.rule_value,
        rule.access.to_string(),
        rule.justification,
        rule.source,
        rule.valid_until,
    )
    .fetch_one(conn)
    .await?;
    Ok(RuleId::new(id))
}

async fn correct_rule_on(
    conn: &mut PgConnection,
    correction: &RuleCorrection<'_>,
) -> AuthzResult<usize> {
    let result = sqlx::query!(
        r#"
        UPDATE access_control_rules
        SET access = $2, justification = $3, source = $4, valid_until = $5, updated_at = NOW()
        WHERE id = $1
        "#,
        correction.rule_id as _,
        correction.access.to_string(),
        correction.justification,
        correction.source,
        correction.valid_until,
    )
    .execute(conn)
    .await?;
    Ok(count(result.rows_affected()))
}

async fn delete_rules_on(conn: &mut PgConnection, ids: &[RuleId]) -> AuthzResult<usize> {
    if ids.is_empty() {
        return Ok(0);
    }
    let ids: Vec<String> = ids.iter().map(|id| id.as_str().to_owned()).collect();
    let result = sqlx::query!(
        r#"DELETE FROM access_control_rules WHERE id = ANY($1) AND rule_type <> 'user'"#,
        &ids,
    )
    .execute(conn)
    .await?;
    Ok(count(result.rows_affected()))
}

async fn clear_justifications_on(conn: &mut PgConnection, ids: &[RuleId]) -> AuthzResult<usize> {
    if ids.is_empty() {
        return Ok(0);
    }
    let ids: Vec<String> = ids.iter().map(|id| id.as_str().to_owned()).collect();
    let result = sqlx::query!(
        r#"
        UPDATE access_control_rules
        SET justification = NULL, updated_at = NOW()
        WHERE id = ANY($1) AND justification IS NOT NULL
        "#,
        &ids,
    )
    .execute(conn)
    .await?;
    Ok(count(result.rows_affected()))
}

async fn delete_unruled_on(
    conn: &mut PgConnection,
    retirement: &EntityRetirement<'_>,
) -> AuthzResult<bool> {
    let result = sqlx::query!(
        r#"
        DELETE FROM access_control_entities e
        WHERE e.entity_type = $1 AND e.entity_id = $2 AND e.source = $3
          AND NOT EXISTS (
              SELECT 1 FROM access_control_rules r
              WHERE r.entity_type = e.entity_type AND r.entity_id = e.entity_id)
        "#,
        retirement.kind.as_str(),
        retirement.entity_id,
        retirement.source,
    )
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}
