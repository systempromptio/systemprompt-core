//! The admission write for a gateway request, in one transaction.
//!
//! Everything the gateway records about a request before it calls upstream
//! (the request row and its attributions, client evidence, the request
//! payload and offered tools, the canonical messages, the route and served
//! provider, the system-prompt override, the prepared-body digest, the
//! request-phase safety findings and the governance decisions) commits
//! together, so a request row never exists without its decision row. The route,
//! served hop, system-prompt override and memory recall are columns of the
//! request row's insert, so the rollup rows its statement triggers maintain are
//! locked once, by that insert, in the triggers' order. The prepared-body
//! digest and the findings stay best-effort: each runs under its own savepoint,
//! so a failure is logged and rolled back without losing the request row,
//! except a deadlock or serialization failure, which fails the transaction.
//!
//! A transaction Postgres aborts as one side of a deadlock or serialization
//! conflict runs again through `retry_transaction_conflicts`, a bounded number
//! of times.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value;
use sqlx::{Acquire, Postgres, Transaction};
use systemprompt_database::retry_transaction_conflicts;
use systemprompt_governance::policy::{DecisionAudit, record_decision_with};
use systemprompt_identifiers::AiRequestId;
use systemprompt_models::origin::ClientEvidence;
use systemprompt_traits::RepositoryError;

use super::AiRequestRepository;
use super::attributions::insert_attributions;
use super::insert::{AdmittedColumns, insert_request_row};
use super::message_operations::{RequestMessageRow, insert_messages_with};
use crate::models::{AiRequestRecord, ServedHop};
use crate::repository::ai_request_client_evidence::upsert_with as upsert_evidence_with;
use crate::repository::ai_request_payloads::{
    UpsertPayloadParams, upsert_offered_tools_with, upsert_prepared_with, upsert_request_with,
};
use crate::repository::ai_safety_findings::{InsertSafetyFinding, insert_many_with};

#[derive(Debug, Clone, Copy)]
pub struct PreparedDigest<'a> {
    pub sha256: &'a str,
    // JSON: client tool definitions, stored verbatim as JSONB.
    pub tools: Option<&'a Value>,
}

#[derive(Debug, Clone, Copy)]
pub struct AdmissionWrite<'a> {
    pub id: &'a AiRequestId,
    pub record: &'a AiRequestRecord,
    pub evidence: &'a ClientEvidence,
    pub payload: UpsertPayloadParams<'a>,
    // JSON: client tool definitions, stored verbatim as JSONB.
    pub offered_tools: Option<&'a Value>,
    pub messages: &'a [RequestMessageRow<'a>],
    pub route_match: Option<&'a str>,
    pub served_hop: Option<ServedHop<'a>>,
    pub system_prompt_override: Option<&'a str>,
    pub memory_recall: Option<&'a str>,
    pub prepared: Option<PreparedDigest<'a>>,
    pub findings: &'a [InsertSafetyFinding<'a>],
    pub decisions: &'a [DecisionAudit],
}

impl AiRequestRepository {
    pub async fn admit(&self, write: AdmissionWrite<'_>) -> Result<(), RepositoryError> {
        retry_transaction_conflicts("AI request admission", || self.admit_once(write)).await
    }

    async fn admit_once(&self, write: AdmissionWrite<'_>) -> Result<(), RepositoryError> {
        let mut tx = self.write_pool().begin().await?;
        let columns = AdmittedColumns {
            has_offered_tools: write.offered_tools.is_some(),
            route_match: write.route_match,
            served_hop: write.served_hop,
            system_prompt_override: write.system_prompt_override,
            memory_recall: write.memory_recall,
        };
        if !insert_request_row(&mut tx, write.id, write.record, columns).await? {
            return Err(RepositoryError::conflict(
                "AI request",
                write.id,
                "already exists",
            ));
        }
        insert_attributions(&mut tx, write.id, &write.record.attribution).await?;
        upsert_evidence_with(&mut *tx, write.id, write.evidence).await?;
        upsert_request_with(&mut *tx, write.id, write.payload).await?;
        if let Some(tools) = write.offered_tools {
            upsert_offered_tools_with(&mut *tx, write.id, tools).await?;
        }
        insert_messages_with(&mut *tx, write.id, write.messages).await?;
        for decision in write.decisions {
            record_decision_with(&mut *tx, decision).await?;
        }
        admit_best_effort(&mut tx, &write).await?;
        tx.commit().await?;
        Ok(())
    }
}

async fn admit_best_effort(
    tx: &mut Transaction<'_, Postgres>,
    write: &AdmissionWrite<'_>,
) -> Result<(), RepositoryError> {
    if let Some(prepared) = write.prepared {
        let mut sp = tx.begin().await?;
        let outcome =
            upsert_prepared_with(&mut *sp, write.id, prepared.sha256, prepared.tools).await;
        settle_savepoint(sp, outcome, "prepared body digest write failed").await?;
    }
    if !write.findings.is_empty() {
        let mut sp = tx.begin().await?;
        let outcome = insert_many_with(&mut *sp, write.findings).await.map(drop);
        settle_savepoint(sp, outcome, "safety findings insert failed").await?;
    }
    Ok(())
}

async fn settle_savepoint(
    sp: Transaction<'_, Postgres>,
    outcome: Result<(), RepositoryError>,
    message: &'static str,
) -> Result<(), RepositoryError> {
    match outcome {
        Ok(()) => sp.commit().await?,
        Err(error) if error.is_serialization_failure() => {
            sp.rollback().await?;
            return Err(error);
        },
        Err(error) => {
            tracing::warn!(%error, "{message}");
            sp.rollback().await?;
        },
    }
    Ok(())
}
