//! [`ToolCallLedgerRepository`]: reads of the `tool_call_ledger` view, the
//! join of a model's tool-call intent to the execution and artifact it led to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{ArtifactId, McpExecutionId};
use systemprompt_traits::RepositoryError;

#[must_use]
#[derive(Debug, Clone)]
pub struct ToolCallLedgerRepository {
    pool: Arc<PgPool>,
}

/// The ledger row of one intent (an `ai_request_tool_calls` id): what ran for
/// it and what it produced. `state` is the view's own classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallLedgerEntry {
    pub intent_id: String,
    pub mcp_execution_id: Option<McpExecutionId>,
    pub artifact_id: Option<ArtifactId>,
    pub state: String,
    pub execution_status: Option<String>,
    pub is_structured: bool,
}

impl ToolCallLedgerRepository {
    pub fn new(db: &DbPool) -> Self {
        Self { pool: db.pool() }
    }

    pub async fn list_for_intents(
        &self,
        intent_ids: &[String],
    ) -> Result<Vec<ToolCallLedgerEntry>, RepositoryError> {
        sqlx::query_as!(
            ToolCallLedgerEntry,
            r#"
            SELECT l.intent_id AS "intent_id!",
                   l.mcp_execution_id AS "mcp_execution_id: McpExecutionId",
                   l.artifact_id AS "artifact_id: ArtifactId",
                   l.state AS "state!",
                   l.execution_status,
                   COALESCE(l.is_structured, FALSE) AS "is_structured!"
            FROM tool_call_ledger l
            WHERE l.intent_id = ANY($1)
            "#,
            intent_ids
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }
}
