//! Insert/update mutations for `ai_requests` rows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::models::rows::AiRequestRow;
use crate::models::{AiRequest, AiRequestRecord, RequestStatus, ServedHop};
use systemprompt_identifiers::{
    AiRequestId, ContextId, GatewayConversationId, ProviderRequestId, SessionId, TaskId, TraceId,
    UserId,
};
use systemprompt_models::text::without_nul;
use systemprompt_traits::RepositoryError;

use super::AiRequestRepository;
use super::attributions::insert_attributions;
use super::insert::{AdmittedColumns, insert_request_row};

impl AiRequestRepository {
    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn update_error(
        &self,
        id: &AiRequestId,
        status: RequestStatus,
        error_message: &str,
    ) -> Result<AiRequest, RepositoryError> {
        let error_message = without_nul(error_message);
        sqlx::query_as!(
            AiRequestRow,
            r#"
            UPDATE ai_requests
            SET status = $1, error_message = $2, completed_at = CURRENT_TIMESTAMP,
                latency_ms = GREATEST(
                    0,
                    EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP - created_at)) * 1000
                )::int,
                updated_at = CURRENT_TIMESTAMP
            WHERE id = $3
            RETURNING id as "id!: AiRequestId",
                      request_id as "request_id!: AiRequestId",
                      user_id as "user_id!: UserId",
                      session_id as "session_id: SessionId",
                      task_id as "task_id: TaskId",
                      context_id as "context_id: ContextId",
                      gateway_conversation_id as "gateway_conversation_id: GatewayConversationId",
                      provider_request_id as "provider_request_id: ProviderRequestId",
                      trace_id as "trace_id: TraceId",
                      provider, model, temperature, top_p, max_tokens, tokens_used,
                      input_tokens, output_tokens, cost_microdollars, latency_ms, upstream_latency_ms, cache_hit,
                      cache_read_tokens, cache_creation_tokens, reasoning_tokens,
                      is_streaming, status AS "status: systemprompt_traits::RequestStatus",
                      client_kind, wire_protocol, client_attestation,
                      error_message, created_at, updated_at, completed_at
            "#,
            status.as_str(),
            error_message.as_ref(),
            id as _
        )
        .fetch_one(self.write_pool())
        .await
        .map(AiRequest::from)
        .map_err(RepositoryError::from)
    }

    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn update_model(&self, id: &AiRequestId, model: &str) -> Result<(), RepositoryError> {
        sqlx::query!(
            r#"UPDATE ai_requests SET model = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2"#,
            model,
            id as _
        )
        .execute(self.write_pool())
        .await?;
        Ok(())
    }

    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn update_system_prompt_override(
        &self,
        id: &AiRequestId,
        descriptor: &str,
    ) -> Result<(), RepositoryError> {
        update_system_prompt_override_with(self.write_pool(), id, descriptor).await
    }

    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn update_served_hop(
        &self,
        id: &AiRequestId,
        hop: ServedHop<'_>,
    ) -> Result<(), RepositoryError> {
        update_served_hop_with(self.write_pool(), id, hop).await
    }

    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn update_billing_source(
        &self,
        id: &AiRequestId,
        billing_source: &str,
    ) -> Result<(), RepositoryError> {
        sqlx::query!(
            r#"UPDATE ai_requests SET billing_source = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2"#,
            billing_source,
            id as _
        )
        .execute(self.write_pool())
        .await?;
        Ok(())
    }

    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn update_route_match(
        &self,
        id: &AiRequestId,
        descriptor: &str,
    ) -> Result<(), RepositoryError> {
        update_route_match_with(self.write_pool(), id, descriptor).await
    }

    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn insert(&self, record: &AiRequestRecord) -> Result<AiRequestId, RepositoryError> {
        self.insert_with_id(&AiRequestId::generate(), record).await
    }

    #[must_use = "this returns a Result that should not be ignored"]
    pub async fn insert_with_id(
        &self,
        id: &AiRequestId,
        record: &AiRequestRecord,
    ) -> Result<AiRequestId, RepositoryError> {
        let mut tx = self.write_pool().begin().await?;
        if !insert_request_row(&mut tx, id, record, AdmittedColumns::default()).await? {
            return Err(RepositoryError::conflict(
                "AI request",
                id,
                "already exists",
            ));
        }
        insert_attributions(&mut tx, id, &record.attribution).await?;
        tx.commit().await?;
        Ok(id.clone())
    }
}

pub(crate) async fn update_served_hop_with<'e, E>(
    executor: E,
    id: &AiRequestId,
    hop: ServedHop<'_>,
) -> Result<(), RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    sqlx::query!(
        r#"UPDATE ai_requests SET served_provider = $1, credential = $2, endpoint = $3,
                   updated_at = CURRENT_TIMESTAMP
               WHERE id = $4"#,
        hop.provider,
        hop.credential,
        hop.endpoint,
        id as _
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub(crate) async fn update_route_match_with<'e, E>(
    executor: E,
    id: &AiRequestId,
    descriptor: &str,
) -> Result<(), RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    sqlx::query!(
        r#"UPDATE ai_requests SET route_match = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2"#,
        descriptor,
        id as _
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub(crate) async fn update_system_prompt_override_with<'e, E>(
    executor: E,
    id: &AiRequestId,
    descriptor: &str,
) -> Result<(), RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    sqlx::query!(
            r#"UPDATE ai_requests SET system_prompt_override = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2"#,
            descriptor,
            id as _
        )
        .execute(executor)
        .await?;
    Ok(())
}
