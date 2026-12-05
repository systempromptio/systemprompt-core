//! The `ai_requests` row insert, carrying every column the gateway knows at
//! admission.
//!
//! Route, served hop, system-prompt override and memory recall are written by
//! the insert itself rather than by updates after it, so an admission touches
//! each rollup row its statement triggers maintain once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::borrow::Cow;

use crate::models::{AiRequestRecord, RequestStatus, ServedHop};
use systemprompt_identifiers::AiRequestId;
use systemprompt_models::attribution::TrafficClass;
use systemprompt_models::text::without_nul;
use systemprompt_traits::RepositoryError;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct AdmittedColumns<'a> {
    pub(super) has_offered_tools: bool,
    pub(super) route_match: Option<&'a str>,
    pub(super) served_hop: Option<ServedHop<'a>>,
    pub(super) system_prompt_override: Option<&'a str>,
    pub(super) memory_recall: Option<&'a str>,
}

fn traffic_of(record: &AiRequestRecord) -> Result<TrafficClass, RepositoryError> {
    TrafficClass::of(&record.attribution).ok_or_else(|| {
        RepositoryError::invalid_argument("attribution.traffic", "not a traffic class")
    })
}

const fn is_terminal(status: RequestStatus) -> bool {
    matches!(
        status,
        RequestStatus::Completed | RequestStatus::Failed | RequestStatus::Rejected
    )
}

fn clean(value: Option<&str>) -> Option<Cow<'_, str>> {
    value.map(without_nul)
}

struct Derived<'a> {
    use_completed_at: bool,
    actor_kind: &'a str,
    actor_id: &'a str,
    traffic: TrafficClass,
    error_message: Option<Cow<'a, str>>,
    credential: Option<&'a str>,
    endpoint: Option<&'a str>,
    route_match: Option<Cow<'a, str>>,
    system_prompt_override: Option<Cow<'a, str>>,
    memory_recall: Option<Cow<'a, str>>,
    served_provider: Option<&'a str>,
    has_offered_tools: bool,
}

impl<'a> Derived<'a> {
    fn of(
        record: &'a AiRequestRecord,
        columns: AdmittedColumns<'a>,
    ) -> Result<Self, RepositoryError> {
        let (actor_kind, actor_id) = record.actor.audit_columns();
        let served = columns.served_hop;
        Ok(Self {
            use_completed_at: is_terminal(record.status),
            actor_kind,
            actor_id,
            traffic: traffic_of(record)?,
            error_message: clean(record.error_message.as_deref()),
            credential: served
                .map(|hop| hop.credential)
                .or_else(|| record.hop.as_ref().map(|hop| hop.credential.as_str())),
            endpoint: served
                .map(|hop| hop.endpoint)
                .or_else(|| record.hop.as_ref().map(|hop| hop.endpoint.as_str())),
            route_match: clean(columns.route_match),
            system_prompt_override: clean(columns.system_prompt_override),
            memory_recall: clean(columns.memory_recall),
            served_provider: served.map(|hop| hop.provider),
            has_offered_tools: columns.has_offered_tools,
        })
    }
}

pub(super) async fn insert_request_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: &AiRequestId,
    record: &AiRequestRecord,
    columns: AdmittedColumns<'_>,
) -> Result<bool, RepositoryError> {
    insert_derived(tx, id, record, Derived::of(record, columns)?).await
}

async fn insert_derived(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: &AiRequestId,
    record: &AiRequestRecord,
    derived: Derived<'_>,
) -> Result<bool, RepositoryError> {
    let inserted = sqlx::query!(
            r#"
            INSERT INTO ai_requests (
                id, request_id, user_id, session_id, task_id, context_id,
                gateway_conversation_id, provider_request_id, trace_id,
                mcp_execution_id, provider, model, max_tokens, tokens_used, input_tokens, output_tokens,
                cache_hit, cache_read_tokens, cache_creation_tokens, is_streaming,
                cost_microdollars, latency_ms, status, error_message,
                actor_kind, actor_id, requested_model, instance_id, reasoning_tokens,
                client_session_id, request_kind, client_kind, wire_protocol,
                client_attestation, api_key_id, has_offered_tools, credential, endpoint,
                traffic, served_provider, route_match, system_prompt_override, memory_recall,
                created_at, updated_at, completed_at
            )
            VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24,
                $25, $26, $27, $28, $29, $31, $32, $33, $34, $35, $36, $37, $38, $39,
                $40, $41, $42, $43, $44,
                CURRENT_TIMESTAMP, CURRENT_TIMESTAMP,
                CASE WHEN $30 THEN CURRENT_TIMESTAMP ELSE NULL END
            )
            ON CONFLICT (id) DO NOTHING
            RETURNING id
            "#,
            id as _,
            record.request_id as _,
            record.user_id as _,
            record.session_id as _,
            record.task_id as _,
            record.context_id as _,
            record.gateway_conversation_id as _,
            record.provider_request_id as _,
            record.trace_id as _,
            record.mcp_execution_id as _,
            record.provider,
            record.model,
            record.max_tokens,
            record.tokens.tokens_used,
            record.tokens.input_tokens,
            record.tokens.output_tokens,
            record.cache.hit,
            record.cache.read_tokens,
            record.cache.creation_tokens,
            record.is_streaming,
            record.cost_microdollars,
            record.latency_ms,
            record.status.as_str(),
            derived.error_message.as_deref(),
            derived.actor_kind,
            derived.actor_id,
            record.requested_model.as_deref(),
            record.instance_id as _,
            record.tokens.reasoning_tokens,
            derived.use_completed_at,
            record.client_session_id as _,
            record.request_kind.as_str(),
            record.origin.client.as_str(),
            record.origin.wire.as_str(),
            record.origin.attestation.as_str(),
            record.attribution.api_key_id as _,
            derived.has_offered_tools,
            derived.credential,
            derived.endpoint,
            derived.traffic.as_str(),
            derived.served_provider,
            derived.route_match.as_deref(),
            derived.system_prompt_override.as_deref(),
            derived.memory_recall.as_deref()
        )
        .fetch_optional(&mut **tx)
        .await?;
    Ok(inserted.is_some())
}
