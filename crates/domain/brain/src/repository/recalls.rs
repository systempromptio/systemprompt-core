//! [`RecallRepository`]: the row of truth for every recall, written after
//! the gateway admits the request, and the stored block a same-turn tool
//! round trip reuses byte for byte.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use systemprompt_identifiers::{
    AiRequestId, BrainRecallId, ContextId, GatewayConversationId, SessionId, UserId, WorkflowId,
};
use systemprompt_traits::RepositoryError;

use super::Pools;
use sqlx::types::Json;
use systemprompt_models::brain::{FactRef, RecallAudit, StoredBlock, WithheldReason};

use crate::models::NewRecall;

const LATE_SKIP: &str = "deadline";

#[derive(Debug, Clone)]
pub struct RecallRepository {
    pools: Pools,
}

impl RecallRepository {
    pub(crate) const fn new(pools: Pools) -> Self {
        Self { pools }
    }

    pub async fn record(
        executor: impl PgExecutor<'_>,
        recall: &NewRecall,
    ) -> Result<BrainRecallId, RepositoryError> {
        let audit = &recall.audit;
        let conversation = &recall.conversation;
        sqlx::query!(
            "INSERT INTO brain_recalls
                 (id, principal_user_id, ai_request_id, gateway_conversation_id, session_id,
                  context_id, client, project, workflow, injected, withheld, tokens, as_of,
                  skipped, rendered_block, reranked)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
            audit.recall_id.as_str(),
            recall.principal.as_str(),
            conversation.ai_request_id.as_ref().map(AiRequestId::as_str),
            conversation
                .gateway_conversation_id
                .as_ref()
                .map(GatewayConversationId::as_str),
            conversation.session_id.as_ref().map(SessionId::as_str),
            conversation.context_id.as_ref().map(ContextId::as_str),
            recall.client.as_str(),
            recall.project.as_deref(),
            recall.workflow.as_ref().map(WorkflowId::as_str),
            serde_json::to_value(&audit.injected)?,
            serde_json::to_value(&audit.withheld)?,
            i32::try_from(audit.tokens).unwrap_or(i32::MAX),
            audit.as_of,
            recall.skipped,
            recall.rendered_block,
            recall
                .reranked
                .as_ref()
                .map(serde_json::to_value)
                .transpose()?,
        )
        .execute(executor)
        .await?;
        Ok(audit.recall_id.clone())
    }

    pub async fn stored_block(
        executor: impl PgExecutor<'_>,
        user: &UserId,
        conversation: &GatewayConversationId,
    ) -> Result<Option<StoredBlock>, RepositoryError> {
        let row = sqlx::query!(
            r#"SELECT rendered_block AS "rendered!", as_of, skipped,
                      injected AS "injected: Json<Vec<FactRef>>"
               FROM brain_recalls
               WHERE principal_user_id = $1 AND gateway_conversation_id = $2
                 AND rendered_block IS NOT NULL
               ORDER BY created_at DESC LIMIT 1"#,
            user.as_str(),
            conversation.as_str(),
        )
        .fetch_optional(executor)
        .await?;
        Ok(row.map(|row| StoredBlock {
            rendered: row.rendered,
            as_of: row.as_of,
            facts: row.injected.0,
            late: row.skipped.as_deref() == Some(LATE_SKIP),
        }))
    }

    pub async fn stored_block_for(
        &self,
        user: &UserId,
        conversation: &GatewayConversationId,
    ) -> Result<Option<StoredBlock>, RepositoryError> {
        Self::stored_block(&*self.pools.read, user, conversation).await
    }

    pub async fn record_detached(
        &self,
        recall: &NewRecall,
    ) -> Result<BrainRecallId, RepositoryError> {
        Self::record(&*self.pools.write, recall).await
    }

    pub async fn audit_for_request(
        &self,
        ai_request_id: &AiRequestId,
    ) -> Result<Option<RecallAudit>, RepositoryError> {
        let row = sqlx::query!(
            r#"SELECT id AS "id: BrainRecallId", as_of, tokens,
                      injected AS "injected: Json<Vec<FactRef>>",
                      withheld AS "withheld: Json<BTreeMap<WithheldReason, u32>>"
               FROM brain_recalls
               WHERE ai_request_id = $1 AND skipped IS NULL
               ORDER BY created_at DESC LIMIT 1"#,
            ai_request_id.as_str(),
        )
        .fetch_optional(&*self.pools.read)
        .await?;
        Ok(row.map(|row| RecallAudit {
            recall_id: row.id,
            injected: row.injected.0,
            withheld: row.withheld.0,
            tokens: u32::try_from(row.tokens).unwrap_or(0),
            as_of: row.as_of,
        }))
    }

    pub async fn purge_before(
        &self,
        cutoff: DateTime<Utc>,
        batch: i64,
    ) -> Result<u64, RepositoryError> {
        let result = sqlx::query!(
            "DELETE FROM brain_recalls WHERE id IN (
                 SELECT id FROM brain_recalls WHERE created_at < $1 LIMIT $2)",
            cutoff,
            batch,
        )
        .execute(&*self.pools.write)
        .await?;
        Ok(result.rows_affected())
    }
}
