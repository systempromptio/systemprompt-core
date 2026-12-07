//! The recall receipts as a person reads them back: a keyset page of
//! summaries (one principal's, or every principal's, each naming the agent
//! that asked when an agent did), one receipt with its
//! injected facts, withheld counts and reranker record, the outcome signals
//! observed on it, and the recall totals since an instant.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use sqlx::types::Json;
use systemprompt_identifiers::{
    AgentName, AiRequestId, BrainFactId, BrainRecallId, GatewayConversationId, SessionId, UserId,
    WorkflowId,
};
use systemprompt_models::brain::views::RecallSummary;
use systemprompt_models::brain::{FactRef, RecallRerank, WithheldReason};
use systemprompt_traits::RepositoryError;

use super::recalls::RecallRepository;
use crate::models::RowCursor;

/// One stored receipt: its summary and what it injected and withheld.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecallReceiptRow {
    pub summary: RecallSummary,
    pub as_of: DateTime<Utc>,
    pub injected: Vec<FactRef>,
    pub withheld: BTreeMap<WithheldReason, u32>,
    pub reranked: Option<RecallRerank>,
    pub rendered_block: Option<String>,
    pub ai_request_id: Option<AiRequestId>,
}

/// How many recalls ran, and how many facts they injected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecallTotals {
    pub recalls: i64,
    pub injected: i64,
}

struct SummaryRow {
    id: BrainRecallId,
    at: DateTime<Utc>,
    principal_user_id: UserId,
    session_id: Option<SessionId>,
    gateway_conversation_id: Option<GatewayConversationId>,
    client: String,
    project: Option<String>,
    workflow: Option<WorkflowId>,
    tokens: i32,
    skipped: Option<String>,
    injected_count: i32,
    withheld_count: i64,
    agent: Option<AgentName>,
}

impl From<SummaryRow> for RecallSummary {
    fn from(row: SummaryRow) -> Self {
        Self {
            id: row.id,
            at: row.at,
            principal_user_id: row.principal_user_id,
            session_id: row.session_id,
            gateway_conversation_id: row.gateway_conversation_id,
            client: row.client,
            project: row.project,
            workflow: row.workflow,
            tokens: u32::try_from(row.tokens).unwrap_or(0),
            skipped: row.skipped,
            injected_count: u32::try_from(row.injected_count).unwrap_or(0),
            withheld_count: u32::try_from(row.withheld_count).unwrap_or(0),
            agent: row.agent,
        }
    }
}

impl RecallRepository {
    pub async fn list_page(
        &self,
        principal: Option<&UserId>,
        after: Option<&RowCursor>,
        limit: i64,
    ) -> Result<Vec<RecallSummary>, RepositoryError> {
        let rows = sqlx::query_as!(
            SummaryRow,
            r#"SELECT id AS "id: BrainRecallId", created_at AS at,
                      principal_user_id AS "principal_user_id: UserId",
                      session_id AS "session_id: SessionId",
                      gateway_conversation_id AS "gateway_conversation_id: GatewayConversationId",
                      client, project, workflow AS "workflow: WorkflowId", tokens, skipped,
                      jsonb_array_length(injected) AS "injected_count!",
                      (SELECT COALESCE(SUM(w.value::bigint), 0)::bigint
                       FROM jsonb_each_text(withheld) w) AS "withheld_count!",
                      agent AS "agent: AgentName"
               FROM brain_recalls
               WHERE ($1::text IS NULL OR principal_user_id = $1)
                 AND ($2::timestamptz IS NULL OR (created_at, id) < ($2, $3::text))
               ORDER BY created_at DESC, id DESC LIMIT $4"#,
            principal as _,
            after.map(|c| c.at),
            after.map(|c| &c.id) as _,
            limit,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows.into_iter().map(RecallSummary::from).collect())
    }

    pub async fn find_receipt(
        &self,
        id: &BrainRecallId,
    ) -> Result<Option<RecallReceiptRow>, RepositoryError> {
        let row = sqlx::query!(
            r#"SELECT id AS "id: BrainRecallId", created_at AS at,
                      principal_user_id AS "principal_user_id: UserId",
                      session_id AS "session_id: SessionId",
                      gateway_conversation_id AS "gateway_conversation_id: GatewayConversationId",
                      client, project, workflow AS "workflow: WorkflowId", tokens, skipped,
                      jsonb_array_length(injected) AS "injected_count!",
                      (SELECT COALESCE(SUM(w.value::bigint), 0)::bigint
                       FROM jsonb_each_text(withheld) w) AS "withheld_count!",
                      agent AS "agent: AgentName",
                      as_of,
                      injected AS "injected: Json<Vec<FactRef>>",
                      withheld AS "withheld: Json<BTreeMap<WithheldReason, u32>>",
                      reranked AS "reranked: Json<RecallRerank>",
                      rendered_block, ai_request_id AS "ai_request_id: AiRequestId"
               FROM brain_recalls WHERE id = $1"#,
            id as _,
        )
        .fetch_optional(&*self.pools.read)
        .await?;
        Ok(row.map(|row| RecallReceiptRow {
            summary: RecallSummary::from(SummaryRow {
                id: row.id,
                at: row.at,
                principal_user_id: row.principal_user_id,
                session_id: row.session_id,
                gateway_conversation_id: row.gateway_conversation_id,
                client: row.client,
                project: row.project,
                workflow: row.workflow,
                tokens: row.tokens,
                skipped: row.skipped,
                injected_count: row.injected_count,
                withheld_count: row.withheld_count,
                agent: row.agent,
            }),
            as_of: row.as_of,
            injected: row.injected.0,
            withheld: row.withheld.0,
            reranked: row.reranked.map(|reranked| reranked.0),
            rendered_block: row.rendered_block,
            ai_request_id: row.ai_request_id,
        }))
    }

    pub async fn list_signals(
        &self,
        id: &BrainRecallId,
    ) -> Result<Vec<(BrainFactId, String)>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT fact_id AS "fact_id: BrainFactId", signal FROM brain_outcomes
               WHERE recall_id = $1 ORDER BY fact_id, signal"#,
            id as _,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.fact_id, row.signal))
            .collect())
    }

    pub async fn get_totals_since(
        &self,
        principal: Option<&UserId>,
        since: DateTime<Utc>,
    ) -> Result<RecallTotals, RepositoryError> {
        let row = sqlx::query!(
            r#"SELECT count(*) AS "recalls!",
                      COALESCE(SUM(jsonb_array_length(injected)) FILTER (WHERE skipped IS NULL), 0)::bigint
                          AS "injected!"
               FROM brain_recalls
               WHERE created_at >= $2 AND ($1::text IS NULL OR principal_user_id = $1)"#,
            principal as _,
            since,
        )
        .fetch_one(&*self.pools.read)
        .await?;
        Ok(RecallTotals {
            recalls: row.recalls,
            injected: row.injected,
        })
    }
}
