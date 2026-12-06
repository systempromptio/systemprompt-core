//! [`FactRevisionRepository`]: the append-only revision history. Rows are
//! inserted by [`super::FactRepository`] alongside the change they record
//! and never updated.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::types::Json;
use sqlx::{PgConnection, PgExecutor};
use systemprompt_identifiers::{BrainFactId, BrainFactRevisionId, UserId};
use systemprompt_models::brain::{FactRevision, FactScope, FactStatus};
use systemprompt_traits::RepositoryError;

use super::Pools;
use crate::models::{FieldMap, NewRevision, RevisionRow};

#[derive(Debug, Clone)]
pub struct FactRevisionRepository {
    pools: Pools,
}

impl FactRevisionRepository {
    pub(crate) const fn new(pools: Pools) -> Self {
        Self { pools }
    }

    pub(super) async fn insert(
        conn: &mut PgConnection,
        revision: &NewRevision,
    ) -> Result<FactRevision, RepositoryError> {
        let id = BrainFactRevisionId::generate();
        let from = revision.moved.as_ref().and_then(|m| m.from.as_ref());
        let to = revision.moved.as_ref().and_then(|m| m.to.as_ref());
        let row = sqlx::query_as!(
            RevisionRow,
            r#"INSERT INTO brain_fact_revisions
                   (id, fact_id, revision, change, actor_user_id, status, statement, fields,
                    scope_from_level, scope_from_key, scope_to_level, scope_to_key)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
               RETURNING id AS "id: BrainFactRevisionId", fact_id AS "fact_id: BrainFactId",
                         revision, change, actor_user_id AS "actor_user_id: UserId",
                         status AS "status: FactStatus",
                         statement, fields AS "fields: Json<FieldMap>",
                         scope_from_level, scope_from_key, scope_to_level, scope_to_key,
                         recorded_at"#,
            id as _,
            revision.fact_id as _,
            revision.revision,
            revision.change.as_str(),
            revision.actor as _,
            revision.status.as_str(),
            revision.statement,
            serde_json::Value::Object(revision.fields.clone()),
            from.map(|scope| scope.level().as_str()),
            from.and_then(FactScope::key),
            to.map(|scope| scope.level().as_str()),
            to.and_then(FactScope::key),
        )
        .fetch_one(conn)
        .await?;
        FactRevision::try_from(row)
    }

    pub async fn list(&self, fact_id: &BrainFactId) -> Result<Vec<FactRevision>, RepositoryError> {
        Self::list_on(&*self.pools.read, fact_id).await
    }

    pub async fn list_on(
        executor: impl PgExecutor<'_>,
        fact_id: &BrainFactId,
    ) -> Result<Vec<FactRevision>, RepositoryError> {
        sqlx::query_as!(
            RevisionRow,
            r#"SELECT id AS "id: BrainFactRevisionId", fact_id AS "fact_id: BrainFactId",
                      revision, change, actor_user_id AS "actor_user_id: UserId",
                         status AS "status: FactStatus",
                      statement, fields AS "fields: Json<FieldMap>",
                      scope_from_level, scope_from_key, scope_to_level, scope_to_key,
                      recorded_at
               FROM brain_fact_revisions WHERE fact_id = $1 ORDER BY revision"#,
            fact_id as _,
        )
        .fetch_all(executor)
        .await?
        .into_iter()
        .map(FactRevision::try_from)
        .collect()
    }
}
