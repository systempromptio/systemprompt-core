//! Reads from `mcp_artifacts`, by artifact id, execution, client call id,
//! server, and session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{McpArtifactRecord, McpArtifactRepository};
use crate::error::McpDomainResult;
use crate::models::rows::McpArtifactRow;
use systemprompt_identifiers::{
    AiToolCallId, ArtifactId, ContextId, McpExecutionId, McpServerId, SessionId, TraceId, UserId,
};

impl McpArtifactRepository {
    pub async fn find_owned(
        &self,
        artifact_id: &ArtifactId,
        owner: &UserId,
    ) -> McpDomainResult<Option<McpArtifactRecord>> {
        self.find_visible(artifact_id, Some(owner)).await
    }

    pub async fn find_visible(
        &self,
        artifact_id: &ArtifactId,
        owner: Option<&UserId>,
    ) -> McpDomainResult<Option<McpArtifactRecord>> {
        Ok(sqlx::query_as!(
            McpArtifactRow,
            r#"
            SELECT
                id as "id!",
                artifact_id as "artifact_id!: ArtifactId",
                mcp_execution_id as "mcp_execution_id!: McpExecutionId",
                context_id as "context_id: ContextId",
                user_id as "user_id: UserId",
                session_id as "session_id: SessionId",
                trace_id as "trace_id: TraceId",
                ai_tool_call_id as "ai_tool_call_id: AiToolCallId",
                server_name as "server_name!",
                tool_name,
                artifact_type as "artifact_type!",
                title,
                source as "source!",
                last_seen_source,
                data as "data!",
                metadata,
                payload_sha256,
                payload_bytes,
                is_structured as "is_structured!",
                has_ui_resource as "has_ui_resource!",
                is_error as "is_error!",
                secret_redactions as "secret_redactions!",
                created_at as "created_at!",
                expires_at
            FROM mcp_artifacts
            WHERE (expires_at IS NULL OR expires_at > NOW())
              AND artifact_id = $1
              AND ($2::text IS NULL OR user_id = $2)
            "#,
            artifact_id as _,
            owner as _
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(McpArtifactRecord::from))
    }

    pub async fn find_by_execution_id(
        &self,
        mcp_execution_id: &McpExecutionId,
    ) -> McpDomainResult<Option<McpArtifactRecord>> {
        Ok(sqlx::query_as!(
            McpArtifactRow,
            r#"
            SELECT
                id as "id!",
                artifact_id as "artifact_id!: ArtifactId",
                mcp_execution_id as "mcp_execution_id!: McpExecutionId",
                context_id as "context_id: ContextId",
                user_id as "user_id: UserId",
                session_id as "session_id: SessionId",
                trace_id as "trace_id: TraceId",
                ai_tool_call_id as "ai_tool_call_id: AiToolCallId",
                server_name as "server_name!",
                tool_name,
                artifact_type as "artifact_type!",
                title,
                source as "source!",
                last_seen_source,
                data as "data!",
                metadata,
                payload_sha256,
                payload_bytes,
                is_structured as "is_structured!",
                has_ui_resource as "has_ui_resource!",
                is_error as "is_error!",
                secret_redactions as "secret_redactions!",
                created_at as "created_at!",
                expires_at
            FROM mcp_artifacts
            WHERE (expires_at IS NULL OR expires_at > NOW())
              AND mcp_execution_id = $1
            "#,
            mcp_execution_id as _
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(McpArtifactRecord::from))
    }

    pub async fn find_by_ai_tool_call_id(
        &self,
        ai_tool_call_id: &AiToolCallId,
    ) -> McpDomainResult<Option<McpArtifactRecord>> {
        Ok(sqlx::query_as!(
            McpArtifactRow,
            r#"
            SELECT
                id as "id!",
                artifact_id as "artifact_id!: ArtifactId",
                mcp_execution_id as "mcp_execution_id!: McpExecutionId",
                context_id as "context_id: ContextId",
                user_id as "user_id: UserId",
                session_id as "session_id: SessionId",
                trace_id as "trace_id: TraceId",
                ai_tool_call_id as "ai_tool_call_id: AiToolCallId",
                server_name as "server_name!",
                tool_name,
                artifact_type as "artifact_type!",
                title,
                source as "source!",
                last_seen_source,
                data as "data!",
                metadata,
                payload_sha256,
                payload_bytes,
                is_structured as "is_structured!",
                has_ui_resource as "has_ui_resource!",
                is_error as "is_error!",
                secret_redactions as "secret_redactions!",
                created_at as "created_at!",
                expires_at
            FROM mcp_artifacts
            WHERE (expires_at IS NULL OR expires_at > NOW())
              AND ai_tool_call_id = $1
            ORDER BY created_at DESC
            LIMIT 1
            "#,
            ai_tool_call_id as _
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(McpArtifactRecord::from))
    }

    pub async fn list_by_server(
        &self,
        server_name: &McpServerId,
        limit: i64,
    ) -> McpDomainResult<Vec<McpArtifactRecord>> {
        Ok(sqlx::query_as!(
            McpArtifactRow,
            r#"
            SELECT
                id as "id!",
                artifact_id as "artifact_id!: ArtifactId",
                mcp_execution_id as "mcp_execution_id!: McpExecutionId",
                context_id as "context_id: ContextId",
                user_id as "user_id: UserId",
                session_id as "session_id: SessionId",
                trace_id as "trace_id: TraceId",
                ai_tool_call_id as "ai_tool_call_id: AiToolCallId",
                server_name as "server_name!",
                tool_name,
                artifact_type as "artifact_type!",
                title,
                source as "source!",
                last_seen_source,
                data as "data!",
                metadata,
                payload_sha256,
                payload_bytes,
                is_structured as "is_structured!",
                has_ui_resource as "has_ui_resource!",
                is_error as "is_error!",
                secret_redactions as "secret_redactions!",
                created_at as "created_at!",
                expires_at
            FROM mcp_artifacts
            WHERE (expires_at IS NULL OR expires_at > NOW())
              AND server_name = $1
            ORDER BY created_at DESC
            LIMIT $2
            "#,
            server_name as _,
            limit
        )
        .fetch_all(&*self.pool)
        .await?
        .into_iter()
        .map(McpArtifactRecord::from)
        .collect())
    }

    pub async fn list_by_session(
        &self,
        session_id: &SessionId,
        limit: i64,
    ) -> McpDomainResult<Vec<McpArtifactRecord>> {
        Ok(sqlx::query_as!(
            McpArtifactRow,
            r#"
            SELECT
                id as "id!",
                artifact_id as "artifact_id!: ArtifactId",
                mcp_execution_id as "mcp_execution_id!: McpExecutionId",
                context_id as "context_id: ContextId",
                user_id as "user_id: UserId",
                session_id as "session_id: SessionId",
                trace_id as "trace_id: TraceId",
                ai_tool_call_id as "ai_tool_call_id: AiToolCallId",
                server_name as "server_name!",
                tool_name,
                artifact_type as "artifact_type!",
                title,
                source as "source!",
                last_seen_source,
                data as "data!",
                metadata,
                payload_sha256,
                payload_bytes,
                is_structured as "is_structured!",
                has_ui_resource as "has_ui_resource!",
                is_error as "is_error!",
                secret_redactions as "secret_redactions!",
                created_at as "created_at!",
                expires_at
            FROM mcp_artifacts
            WHERE (expires_at IS NULL OR expires_at > NOW())
              AND session_id = $1
            ORDER BY created_at DESC
            LIMIT $2
            "#,
            session_id as _,
            limit
        )
        .fetch_all(&*self.pool)
        .await?
        .into_iter()
        .map(McpArtifactRecord::from)
        .collect())
    }
}
