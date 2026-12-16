//! Admission writes held on the audit until the request commits.
//!
//! `open` and the pre-dispatch stages describe the request row, its payload,
//! messages, route, prepared body, request-phase findings and governance
//! decisions; nothing is
//! written until [`GatewayAudit::commit_admission`] sends them in one
//! transaction, right before the upstream call or on the first failure path.
//! Holding the rows in memory rather than an open transaction keeps no pooled
//! connection pinned while quota and extension guards acquire their own.
//! Once committed, the setters fall back to their direct per-field writes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::Value;
use sha2::{Digest, Sha256};
use systemprompt_ai::models::{AiRequestRecord, ServedHop};
use systemprompt_ai::repository::{
    AdmissionWrite, InsertSafetyFinding, PreparedDigest, RequestMessageRow, UpsertPayloadParams,
};
use systemprompt_governance::policy::DecisionAudit;

use super::GatewayAudit;
use super::payload::PayloadCapture;
use crate::error::{GatewayAuditError, GatewayAuditResult as Result};

pub(super) struct PendingAdmission {
    pub(super) record: AiRequestRecord,
    pub(super) capture: PayloadCapture,
    // JSON: client tool definitions, stored verbatim as JSONB.
    pub(super) offered_tools: Option<Value>,
    pub(super) messages: Vec<(&'static str, String)>,
    route_match: Option<String>,
    served_hop: Option<OwnedHop>,
    system_prompt_override: Option<String>,
    memory_recall: Option<String>,
    // JSON: client tool definitions, stored verbatim as JSONB.
    prepared: Option<(String, Option<Value>)>,
    findings: Vec<PendingFinding>,
    decisions: Vec<DecisionAudit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OwnedHop {
    pub(super) provider: String,
    pub(super) credential: String,
    pub(super) endpoint: String,
}

impl OwnedHop {
    pub(super) fn as_served(&self) -> ServedHop<'_> {
        ServedHop {
            provider: &self.provider,
            credential: &self.credential,
            endpoint: &self.endpoint,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PendingFinding {
    pub(crate) phase: String,
    pub(crate) severity: String,
    pub(crate) category: String,
    pub(crate) scanner: String,
    pub(crate) excerpt: Option<String>,
    pub(crate) blocked: bool,
}

impl PendingAdmission {
    pub(super) const fn new(
        record: AiRequestRecord,
        capture: PayloadCapture,
        // JSON: client tool definitions, stored verbatim as JSONB.
        offered_tools: Option<Value>,
        messages: Vec<(&'static str, String)>,
    ) -> Self {
        Self {
            record,
            capture,
            offered_tools,
            messages,
            route_match: None,
            served_hop: None,
            system_prompt_override: None,
            memory_recall: None,
            prepared: None,
            findings: Vec::new(),
            decisions: Vec::new(),
        }
    }
}

impl GatewayAudit {
    fn stash(&self, apply: impl FnOnce(&mut PendingAdmission)) -> bool {
        let Ok(mut slot) = self.admission.lock() else {
            return false;
        };
        slot.as_mut().map(apply).is_some()
    }

    pub(super) fn stash_route_match(&self, descriptor: &str) -> bool {
        self.stash(|p| p.route_match = Some(descriptor.to_owned()))
    }

    pub(super) fn stash_served_hop(&self, hop: &OwnedHop) -> bool {
        self.stash(|p| p.served_hop = Some(hop.clone()))
    }

    pub(super) fn stash_system_prompt_override(&self, descriptor: &str) -> bool {
        self.stash(|p| p.system_prompt_override = Some(descriptor.to_owned()))
    }

    fn stash_memory_recall(&self, descriptor: &str) -> bool {
        self.stash(|p| p.memory_recall = Some(descriptor.to_owned()))
    }

    pub async fn set_memory_recall(&self, descriptor: &str) {
        if self.stash_memory_recall(descriptor) {
            return;
        }
        if let Err(e) = self
            .requests
            .update_memory_recall(&self.ctx.ai_request_id, descriptor)
            .await
        {
            tracing::warn!(error = %e, "update_memory_recall failed");
        }
    }

    // JSON: client tool definitions, stored verbatim as JSONB.
    pub(super) fn stash_prepared(&self, sha256: &str, tools: Option<&Value>) -> bool {
        self.stash(|p| p.prepared = Some((sha256.to_owned(), tools.cloned())))
    }

    pub(crate) fn stash_request_findings(&self, findings: &[PendingFinding]) -> bool {
        self.stash(|p| p.findings.extend_from_slice(findings))
    }

    pub(crate) fn stash_decision(&self, decision: DecisionAudit) -> Option<DecisionAudit> {
        let Ok(mut slot) = self.admission.lock() else {
            return Some(decision);
        };
        match slot.as_mut() {
            Some(pending) => {
                pending.decisions.push(decision);
                None
            },
            None => Some(decision),
        }
    }

    pub async fn commit_admission(&self) -> Result<()> {
        let pending = self
            .admission
            .lock()
            .map_err(|_poisoned| GatewayAuditError::Invariant("admission slot poisoned"))?
            .take();
        let Some(pending) = pending else {
            return Ok(());
        };
        self.write_admission(&pending).await?;
        let admitted = i32::try_from(pending.messages.len()).unwrap_or(i32::MAX);
        self.admitted_messages.get_or_init(|| admitted);
        let lease = super::journal::reserve(
            &self.settlement.journal,
            super::journal::Receipt::pending(
                self.ctx.ai_request_id.clone(),
                self.ctx.user_id.clone(),
                self.ctx.session_id.clone(),
            ),
        )
        .await?;
        self.journal_lease
            .set(lease)
            .map_err(|_existing_lease| GatewayAuditError::Invariant("Audit already admitted"))?;
        Ok(())
    }

    async fn write_admission(&self, pending: &PendingAdmission) -> Result<()> {
        let messages: Vec<RequestMessageRow<'_>> = pending
            .messages
            .iter()
            .zip(0i32..)
            .map(|((role, content), sequence_number)| RequestMessageRow {
                role,
                content,
                sequence_number,
            })
            .collect();
        let findings: Vec<InsertSafetyFinding<'_>> = pending
            .findings
            .iter()
            .map(|f| InsertSafetyFinding {
                ai_request_id: &self.ctx.ai_request_id,
                phase: &f.phase,
                severity: &f.severity,
                category: &f.category,
                scanner: &f.scanner,
                excerpt: f.excerpt.as_deref(),
                blocked: f.blocked,
            })
            .collect();
        let message_chain = message_chain(&pending.messages);
        let capture = &pending.capture;
        self.requests
            .admit(&AdmissionWrite {
                id: &self.ctx.ai_request_id,
                record: &pending.record,
                evidence: &self.ctx.evidence,
                payload: UpsertPayloadParams {
                    body: capture.json.as_ref(),
                    excerpt: capture.excerpt.as_deref(),
                    truncated: capture.truncated,
                    bytes: Some(capture.byte_len),
                    sha256: Some(&capture.sha256),
                },
                offered_tools: pending.offered_tools.as_ref(),
                messages: &messages,
                message_chain: &message_chain,
                route_match: pending.route_match.as_deref(),
                served_hop: pending.served_hop.as_ref().map(OwnedHop::as_served),
                system_prompt_override: pending.system_prompt_override.as_deref(),
                memory_recall: pending.memory_recall.as_deref(),
                prepared: pending
                    .prepared
                    .as_ref()
                    .map(|(sha256, tools)| PreparedDigest {
                        sha256,
                        tools: tools.as_ref(),
                    }),
                findings: &findings,
                decisions: &pending.decisions,
            })
            .await?;
        Ok(())
    }
}

fn message_chain(messages: &[(&'static str, String)]) -> Vec<String> {
    let mut chain = Vec::with_capacity(messages.len());
    let mut previous = String::new();
    for (role, content) in messages {
        let mut hasher = Sha256::new();
        hasher.update(previous.as_bytes());
        hasher.update([0]);
        hasher.update(role.as_bytes());
        hasher.update([0]);
        hasher.update(content.as_bytes());
        previous = hex::encode(hasher.finalize());
        chain.push(previous.clone());
    }
    chain
}
