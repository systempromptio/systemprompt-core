//! Access-control rule persistence.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::str::FromStr;

use systemprompt_identifiers::RuleId;

use super::{AccessControlRepository, ExportRuleRow, UpsertRuleParams};
use crate::authz::error::AuthzResult;
use crate::authz::types::{Access, AccessRule, EntityKind, RuleGrant, RuleRecord, RuleType};

/// The committed config version the parent-chain cache revalidates against.
///
/// Every statement that writes `access_control_rules` or
/// `access_control_entities` bumps the single `config_version` row from a
/// statement trigger, and that row update serialises plane writers until they
/// commit, so the version strictly increases in commit order. Row counts and
/// `MAX(updated_at)` do not: a rule deleted while another is inserted leaves
/// the count unchanged, and a transaction stamped earlier can commit later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainFingerprint {
    pub version: i64,
}

impl AccessControlRepository {
    pub async fn chain_fingerprint(&self) -> AuthzResult<ChainFingerprint> {
        let version = sqlx::query_scalar!(
            r#"SELECT COALESCE((SELECT version FROM config_version WHERE id = 1), 0) AS "version!""#,
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(ChainFingerprint { version })
    }

    pub async fn list_role_rules_for_export(&self) -> AuthzResult<Vec<ExportRuleRow>> {
        let rows = sqlx::query_as!(
            ExportRuleRow,
            r#"
            SELECT entity_type, entity_id, rule_type, rule_value, access, justification
            FROM access_control_rules
            WHERE rule_type = 'role'
            ORDER BY entity_type, entity_id, access, rule_type, rule_value
            "#,
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn list_rule_records(
        &self,
        kind: Option<EntityKind>,
        entity_id: Option<&str>,
    ) -> AuthzResult<Vec<RuleRecord>> {
        let rows = sqlx::query!(
            r#"
            SELECT id, entity_type AS "kind: EntityKind", entity_id, rule_type, rule_value,
                   access, justification, source, valid_until, created_at, updated_at
            FROM access_control_rules
            WHERE ($1::text IS NULL OR entity_type = $1)
              AND ($2::text IS NULL OR entity_id = $2)
            ORDER BY entity_type, entity_id, rule_type, rule_value
            "#,
            kind.map(EntityKind::as_str),
            entity_id,
        )
        .fetch_all(&*self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(RuleRecord {
                kind: row.kind,
                entity_id: row.entity_id,
                rule: AccessRule {
                    id: RuleId::new(row.id),
                    rule_type: RuleType::from(row.rule_type.as_str()),
                    rule_value: row.rule_value,
                    access: Access::from_str(&row.access)?,
                    justification: row.justification,
                },
                source: row.source,
                valid_until: row.valid_until,
                created_at: row.created_at,
                updated_at: row.updated_at,
            });
        }
        Ok(out)
    }

    pub async fn replace_entity_rules(
        &self,
        entities: &[(EntityKind, String)],
        grants: &[RuleGrant<'_>],
        source: &str,
    ) -> AuthzResult<()> {
        let rule_types: Vec<String> = grants.iter().map(|g| g.rule_type.to_string()).collect();
        let rule_values: Vec<String> = grants.iter().map(|g| g.rule_value.to_owned()).collect();
        let mut tx = self.write_pool.begin().await?;
        for (kind, entity_id) in entities {
            sqlx::query!(
                r#"
                INSERT INTO access_control_entities (entity_type, entity_id, default_included, source)
                VALUES ($1, $2, false, $3)
                ON CONFLICT (entity_type, entity_id) DO NOTHING
                "#,
                kind.as_str(),
                entity_id,
                source,
            )
            .execute(&mut *tx)
            .await?;
            for grant in grants {
                sqlx::query!(
                    r#"
                    INSERT INTO access_control_rules
                        (id, entity_type, entity_id, rule_type, rule_value, access, justification, source)
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                    ON CONFLICT (entity_type, entity_id, rule_type, rule_value) DO UPDATE SET
                        access = EXCLUDED.access,
                        justification = COALESCE(EXCLUDED.justification, access_control_rules.justification),
                        source = CASE
                            WHEN access_control_rules.access = EXCLUDED.access
                             AND EXCLUDED.justification IS NULL THEN access_control_rules.source
                            ELSE EXCLUDED.source
                        END,
                        updated_at = CASE
                            WHEN access_control_rules.access = EXCLUDED.access
                             AND EXCLUDED.justification IS NULL THEN access_control_rules.updated_at
                            ELSE NOW()
                        END
                    "#,
                    RuleId::generate() as _,
                    kind.as_str(),
                    entity_id,
                    grant.rule_type.to_string(),
                    grant.rule_value,
                    grant.access.to_string(),
                    grant.justification,
                    source,
                )
                .execute(&mut *tx)
                .await?;
            }
            sqlx::query!(
                r#"
                DELETE FROM access_control_rules
                WHERE entity_type = $1 AND entity_id = $2
                  AND (rule_type, rule_value) NOT IN (
                      SELECT t, v FROM UNNEST($3::text[], $4::text[]) AS kept(t, v)
                  )
                "#,
                kind.as_str(),
                entity_id,
                &rule_types,
                &rule_values,
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn list_rules_for_entity(
        &self,
        entity_type: EntityKind,
        entity_id: &str,
    ) -> AuthzResult<Vec<AccessRule>> {
        let rows = sqlx::query!(
            r#"
            SELECT id, rule_type, rule_value, access, justification
            FROM access_control_rules
            WHERE entity_type = $1 AND entity_id = $2
              AND (valid_until IS NULL OR valid_until > NOW())
            ORDER BY rule_type, rule_value
            "#,
            entity_type.as_str(),
            entity_id,
        )
        .fetch_all(&*self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(AccessRule {
                id: RuleId::new(row.id),
                rule_type: RuleType::from(row.rule_type.as_str()),
                rule_value: row.rule_value,
                access: Access::from_str(&row.access)?,
                justification: row.justification,
            });
        }
        Ok(out)
    }

    pub async fn list_rules_bulk(
        &self,
        entity_type: EntityKind,
        entity_ids: &[String],
    ) -> AuthzResult<HashMap<String, Vec<AccessRule>>> {
        let mut out: HashMap<String, Vec<AccessRule>> = HashMap::with_capacity(entity_ids.len());
        for id in entity_ids {
            out.entry(id.clone()).or_default();
        }
        if entity_ids.is_empty() {
            return Ok(out);
        }
        let rows = sqlx::query!(
            r#"
            SELECT entity_id, id, rule_type, rule_value, access, justification
            FROM access_control_rules
            WHERE entity_type = $1 AND entity_id = ANY($2)
              AND (valid_until IS NULL OR valid_until > NOW())
            ORDER BY entity_id, rule_type, rule_value
            "#,
            entity_type.as_str(),
            entity_ids,
        )
        .fetch_all(&*self.pool)
        .await?;

        for row in rows {
            let rule = AccessRule {
                id: RuleId::new(row.id),
                rule_type: RuleType::from(row.rule_type.as_str()),
                rule_value: row.rule_value,
                access: Access::from_str(&row.access)?,
                justification: row.justification,
            };
            out.entry(row.entity_id).or_default().push(rule);
        }
        Ok(out)
    }

    pub async fn upsert_rule(&self, params: UpsertRuleParams<'_>) -> AuthzResult<AccessRule> {
        let id = RuleId::generate();
        let rule_type_str = params.rule_type.to_string();
        let access_str = params.access.to_string();
        let row = sqlx::query!(
            r#"
            INSERT INTO access_control_rules
                (id, entity_type, entity_id, rule_type, rule_value, access, justification, source)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (entity_type, entity_id, rule_type, rule_value)
            DO UPDATE SET
                access = EXCLUDED.access,
                justification = COALESCE(EXCLUDED.justification, access_control_rules.justification),
                source = EXCLUDED.source,
                updated_at = NOW()
            RETURNING id, rule_type, rule_value, access, justification
            "#,
            id as _,
            params.entity_type.as_str(),
            params.entity_id,
            rule_type_str,
            params.rule_value,
            access_str,
            params.justification,
            params.source,
        )
        .fetch_one(&*self.write_pool)
        .await?;

        Ok(AccessRule {
            id: RuleId::new(row.id),
            rule_type: RuleType::from(row.rule_type.as_str()),
            rule_value: row.rule_value,
            access: Access::from_str(&row.access)?,
            justification: row.justification,
        })
    }

    pub async fn set_justification(
        &self,
        rule_id: &RuleId,
        justification: Option<&str>,
    ) -> AuthzResult<bool> {
        let result = sqlx::query!(
            r#"UPDATE access_control_rules SET justification = $2, updated_at = NOW() WHERE id = $1"#,
            rule_id as _,
            justification,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_rule(&self, rule_id: &RuleId) -> AuthzResult<bool> {
        let result = sqlx::query!(
            r#"DELETE FROM access_control_rules WHERE id = $1"#,
            rule_id as _,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }
}
