//! Message-row operations linked to AI requests.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::models::rows::AiRequestToolCallRow;
use crate::models::{AiRequestMessage, AiRequestToolCall, ArgsCheck};
use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AiRequestId, AiToolCallId, McpExecutionId, McpToolName};
use systemprompt_models::ai::StoredMessageRole;
use systemprompt_models::text::without_nul;
use systemprompt_traits::RepositoryError;
use uuid::Uuid;

use super::repository::AiRequestRepository;

/// How many message and tool-call rows one request stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestChildCounts {
    pub request_id: AiRequestId,
    pub messages: i64,
    pub tool_calls: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct RequestMessageRow<'a> {
    pub role: &'a str,
    pub content: &'a str,
    pub sequence_number: i32,
}

#[derive(Debug)]
pub struct InsertToolCallParams<'a> {
    pub request_id: &'a AiRequestId,
    pub ai_tool_call_id: &'a AiToolCallId,
    pub tool_name: &'a McpToolName,
    pub tool_input: &'a str,
    pub sequence_number: i32,
    pub args: Option<&'a ArgsCheck>,
}

impl AiRequestRepository {
    pub async fn purge_messages_before(
        &self,
        cutoff: DateTime<Utc>,
        batch: i64,
    ) -> Result<u64, RepositoryError> {
        let result = sqlx::query!(
            "DELETE FROM ai_request_messages WHERE ctid = ANY(ARRAY(SELECT ctid FROM ai_request_messages WHERE created_at < $1 LIMIT $2))",
            cutoff,
            batch
        )
        .execute(self.write_pool())
        .await?;
        Ok(result.rows_affected())
    }

    pub async fn insert_message(
        &self,
        request_id: &AiRequestId,
        role: &str,
        content: &str,
        sequence_number: i32,
    ) -> Result<AiRequestMessage, RepositoryError> {
        let id = Uuid::new_v4().to_string();
        let content = without_nul(content);

        sqlx::query_as!(
            AiRequestMessage,
            r#"
            INSERT INTO ai_request_messages (id, request_id, role, content, sequence_number, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
            RETURNING id, request_id as "request_id!: AiRequestId", role as "role: StoredMessageRole", content, sequence_number, name, tool_call_id as "tool_call_id: AiToolCallId", created_at, updated_at
            "#,
            id,
            request_id as _,
            role,
            content.as_ref(),
            sequence_number
        )
        .fetch_one(self.write_pool())
        .await
        .map_err(RepositoryError::from)
    }

    pub async fn insert_messages(
        &self,
        request_id: &AiRequestId,
        messages: &[RequestMessageRow<'_>],
    ) -> Result<u64, RepositoryError> {
        insert_messages_with(self.write_pool(), request_id, messages).await
    }

    pub async fn list_messages(
        &self,
        request_id: &AiRequestId,
    ) -> Result<Vec<AiRequestMessage>, RepositoryError> {
        sqlx::query_as!(
            AiRequestMessage,
            r#"
            SELECT id, request_id as "request_id!: AiRequestId", role as "role: StoredMessageRole", content, sequence_number, name, tool_call_id as "tool_call_id: AiToolCallId", created_at, updated_at
            FROM ai_request_messages
            WHERE request_id = $1
            ORDER BY sequence_number ASC
            "#,
            request_id as _
        )
        .fetch_all(self.pool())
        .await
        .map_err(RepositoryError::from)
    }

    pub async fn list_messages_for_requests(
        &self,
        request_ids: &[AiRequestId],
    ) -> Result<Vec<AiRequestMessage>, RepositoryError> {
        sqlx::query_as!(
            AiRequestMessage,
            r#"
            SELECT m.id, m.request_id as "request_id!: AiRequestId", m.role as "role: StoredMessageRole", m.content, m.sequence_number, m.name, m.tool_call_id as "tool_call_id: AiToolCallId", m.created_at, m.updated_at
            FROM ai_request_messages m
            JOIN ai_requests r ON r.id = m.request_id
            WHERE m.request_id = ANY($1)
            ORDER BY r.created_at ASC, m.request_id, m.sequence_number ASC
            "#,
            request_ids as _
        )
        .fetch_all(self.pool())
        .await
        .map_err(RepositoryError::from)
    }

    pub async fn count_children_for_requests(
        &self,
        request_ids: &[AiRequestId],
    ) -> Result<Vec<RequestChildCounts>, RepositoryError> {
        sqlx::query_as!(
            RequestChildCounts,
            r#"
            SELECT r.id AS "request_id!: AiRequestId",
                   (SELECT COUNT(*) FROM ai_request_messages m WHERE m.request_id = r.id)
                       AS "messages!",
                   (SELECT COUNT(*) FROM ai_request_tool_calls t WHERE t.request_id = r.id)
                       AS "tool_calls!"
            FROM ai_requests r
            WHERE r.id = ANY($1)
            "#,
            request_ids as _
        )
        .fetch_all(self.pool())
        .await
        .map_err(RepositoryError::from)
    }

    pub async fn list_tool_calls_for_requests(
        &self,
        request_ids: &[AiRequestId],
    ) -> Result<Vec<AiRequestToolCall>, RepositoryError> {
        sqlx::query_as!(
            AiRequestToolCallRow,
            r#"
            SELECT t.id, t.request_id as "request_id!: AiRequestId", t.tool_name, t.tool_input, t.mcp_execution_id as "mcp_execution_id: McpExecutionId", t.sequence_number, t.ai_tool_call_id as "ai_tool_call_id: AiToolCallId", t.tool_result_payload, t.created_at, t.updated_at
            FROM ai_request_tool_calls t
            JOIN ai_requests r ON r.id = t.request_id
            WHERE t.request_id = ANY($1)
            ORDER BY r.created_at ASC, t.request_id, t.sequence_number ASC
            "#,
            request_ids as _
        )
        .fetch_all(self.pool())
        .await
        .map(|rows| rows.into_iter().map(AiRequestToolCall::from).collect())
        .map_err(RepositoryError::from)
    }

    pub async fn insert_tool_call(
        &self,
        params: InsertToolCallParams<'_>,
    ) -> Result<AiRequestToolCall, RepositoryError> {
        let id = Uuid::new_v4().to_string();
        let tool_input = without_nul(params.tool_input);
        let error_path = params
            .args
            .and_then(|args| args.error_path.as_deref())
            .map(without_nul);

        sqlx::query_as!(
            AiRequestToolCallRow,
            r#"
            INSERT INTO ai_request_tool_calls (id, request_id, ai_tool_call_id, tool_name, tool_input, sequence_number, args_validity, args_error_path, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
            RETURNING id, request_id as "request_id!: AiRequestId", tool_name, tool_input, mcp_execution_id as "mcp_execution_id: McpExecutionId", sequence_number, ai_tool_call_id as "ai_tool_call_id: AiToolCallId", tool_result_payload, created_at, updated_at
            "#,
            id,
            params.request_id as _,
            params.ai_tool_call_id as _,
            params.tool_name as _,
            tool_input.as_ref(),
            params.sequence_number,
            params.args.map(|args| args.validity.as_str()),
            error_path.as_deref()
        )
        .fetch_one(self.write_pool())
        .await
        .map(AiRequestToolCall::from)
        .map_err(RepositoryError::from)
    }

    pub async fn list_tool_calls(
        &self,
        request_id: &AiRequestId,
    ) -> Result<Vec<AiRequestToolCall>, RepositoryError> {
        sqlx::query_as!(
            AiRequestToolCallRow,
            r#"
            SELECT id, request_id as "request_id!: AiRequestId", tool_name, tool_input, mcp_execution_id as "mcp_execution_id: McpExecutionId", sequence_number, ai_tool_call_id as "ai_tool_call_id: AiToolCallId", tool_result_payload, created_at, updated_at
            FROM ai_request_tool_calls
            WHERE request_id = $1
            ORDER BY sequence_number ASC
            "#,
            request_id as _
        )
        .fetch_all(self.pool())
        .await
        .map(|rows| rows.into_iter().map(AiRequestToolCall::from).collect())
        .map_err(RepositoryError::from)
    }

    pub async fn find_tool_call_by_ai_id(
        &self,
        ai_tool_call_id: &AiToolCallId,
    ) -> Result<Option<AiRequestToolCall>, RepositoryError> {
        sqlx::query_as!(
            AiRequestToolCallRow,
            r#"
            SELECT id, request_id as "request_id!: AiRequestId", tool_name, tool_input, mcp_execution_id as "mcp_execution_id: McpExecutionId", sequence_number, ai_tool_call_id as "ai_tool_call_id: AiToolCallId", tool_result_payload, created_at, updated_at
            FROM ai_request_tool_calls
            WHERE ai_tool_call_id = $1
            ORDER BY created_at DESC
            LIMIT 1
            "#,
            ai_tool_call_id as _
        )
        .fetch_optional(self.pool())
        .await
        .map(|row| row.map(AiRequestToolCall::from))
        .map_err(RepositoryError::from)
    }
}

pub(crate) async fn insert_messages_with<'e, E>(
    executor: E,
    request_id: &AiRequestId,
    messages: &[RequestMessageRow<'_>],
) -> Result<u64, RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    if messages.is_empty() {
        return Ok(0);
    }
    let mut ids = Vec::with_capacity(messages.len());
    let mut roles = Vec::with_capacity(messages.len());
    let mut contents = Vec::with_capacity(messages.len());
    let mut sequences = Vec::with_capacity(messages.len());
    for message in messages {
        ids.push(Uuid::new_v4().to_string());
        roles.push(message.role.to_owned());
        contents.push(without_nul(message.content).into_owned());
        sequences.push(message.sequence_number);
    }
    let result = sqlx::query!(
            r#"
            INSERT INTO ai_request_messages (id, request_id, role, content, sequence_number, created_at, updated_at)
            SELECT t.id, $1, t.role, t.content, t.sequence_number, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
            FROM UNNEST($2::text[], $3::text[], $4::text[], $5::int4[]) AS t(id, role, content, sequence_number)
            "#,
            request_id as _,
            &ids,
            &roles,
            &contents,
            &sequences
        )
        .execute(executor)
        .await?;
    Ok(result.rows_affected())
}
