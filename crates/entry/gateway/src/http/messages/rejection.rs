//! Persists rejected gateway requests for audit.
//!
//! The rejection row is inserted and marked rejected through
//! `retry_transaction_conflicts`, as an admission is, so a refusal whose write
//! loses a rollup deadlock or serialization conflict still leaves its row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::StatusCode;
use bytes::Bytes;
use systemprompt_ai::models::{AiRequestRecord, RequestKind, RequestStatus};
use systemprompt_ai::repository::{
    AiRequestClientEvidenceRepository, AiRequestPayloadRepository, AiRequestRepository,
    UpsertPayloadParams,
};
use systemprompt_database::retry_transaction_conflicts;
use systemprompt_identifiers::{AiRequestId, InstanceId};
use systemprompt_models::origin::ClientEvidence;

use super::extract::RejectionPartial;

pub async fn persist_rejection(
    repos: &systemprompt_gateway::GatewayRepositories,
    ai_request_id: &AiRequestId,
    partial: &RejectionPartial,
    status: StatusCode,
    message: &str,
) {
    let Some(record) = build_rejection_record(repos.logging.instance_id(), ai_request_id, partial)
    else {
        return;
    };
    write_rejection_record(&repos.requests, ai_request_id, &record, status, message).await;

    if let Some(evidence) = partial.evidence.as_ref() {
        write_rejection_evidence(&repos.client_evidence, ai_request_id, evidence).await;
    }
    if let Some(body) = partial.body.as_ref() {
        write_rejection_payload(&repos.payloads, ai_request_id, body).await;
    }
}

pub fn build_rejection_record(
    instance_id: Option<&InstanceId>,
    ai_request_id: &AiRequestId,
    partial: &RejectionPartial,
) -> Option<AiRequestRecord> {
    let Some(user_id) = partial.user_id.clone() else {
        tracing::debug!(
            ai_request_id = %ai_request_id,
            "No rejection record: request was rejected before it authenticated"
        );
        return None;
    };

    let context_id = partial.context_id.clone().unwrap_or_else(|| {
        partial.session_id.as_ref().map_or_else(
            systemprompt_identifiers::ContextId::generate,
            systemprompt_identifiers::ContextId::derived_from_session,
        )
    });
    let mut builder = AiRequestRecord::builder(
        ai_request_id.clone(),
        user_id,
        context_id,
        partial.origin.clone(),
    )
    .streaming(partial.is_streaming)
    .request_kind(RequestKind::classify(partial.max_tokens))
    .attribution(partial.attribution.clone())
    .rejected();
    if let Some(cs) = &partial.client_session_id {
        builder = builder.client_session_id(cs.clone());
    }
    if let Some(instance_id) = instance_id {
        builder = builder.instance_id(instance_id.clone());
    }
    if let Some(provider) = &partial.provider {
        builder = builder.provider(provider.clone());
    }
    if let Some(model) = &partial.model {
        builder = builder.model(model.clone());
    }
    if let Some(s) = &partial.session_id {
        builder = builder.session_id(s.clone());
    }
    if let Some(t) = &partial.trace_id {
        builder = builder.trace_id(t.clone());
    }
    if let Some(mt) = partial.max_tokens {
        builder = builder.max_tokens(mt);
    }
    Some(builder.build())
}

async fn write_rejection_record(
    repo: &AiRequestRepository,
    ai_request_id: &AiRequestId,
    record: &AiRequestRecord,
    status: StatusCode,
    message: &str,
) {
    let inserted = retry_transaction_conflicts("rejection audit insert", || {
        repo.insert_with_id(ai_request_id, record)
    })
    .await;
    if let Err(e) = inserted {
        tracing::warn!(error = %e, ai_request_id = %ai_request_id, "rejection audit: insert failed");
        return;
    }
    let err_msg = format!("HTTP {}: {message}", status.as_u16());
    let marked = retry_transaction_conflicts("rejection audit status", || {
        repo.update_error(ai_request_id, RequestStatus::Rejected, &err_msg)
    })
    .await;
    if let Err(e) = marked {
        tracing::warn!(error = %e, ai_request_id = %ai_request_id, "rejection audit: update_error failed");
    }
}

async fn write_rejection_evidence(
    repo: &AiRequestClientEvidenceRepository,
    ai_request_id: &AiRequestId,
    evidence: &ClientEvidence,
) {
    if let Err(e) = repo.upsert(ai_request_id, evidence).await {
        tracing::warn!(error = %e, ai_request_id = %ai_request_id, "rejection audit: evidence insert failed");
    }
}

async fn write_rejection_payload(
    payloads: &AiRequestPayloadRepository,
    ai_request_id: &AiRequestId,
    body: &Bytes,
) {
    let bytes_len = body.len().min(i32::MAX as usize) as i32;
    let sha256 = systemprompt_gateway::audit::payload::digest_hex(body);
    let (body_json, excerpt) = match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(json) => (Some(json), None),
        Err(_not_json) => (None, Some(String::from_utf8_lossy(body).to_string())),
    };
    if let Err(e) = payloads
        .upsert_request(
            ai_request_id,
            UpsertPayloadParams {
                body: body_json.as_ref(),
                excerpt: excerpt.as_deref(),
                truncated: false,
                bytes: Some(bytes_len),
                sha256: Some(sha256.as_str()),
            },
        )
        .await
    {
        tracing::warn!(error = %e, ai_request_id = %ai_request_id, "rejection audit: payload insert failed");
    }
}
