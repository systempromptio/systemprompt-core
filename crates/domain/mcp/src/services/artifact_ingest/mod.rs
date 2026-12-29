//! The narrow waist every tool result passes through.
//!
//! An in-process server, the external-MCP proxy tap, a gateway `tool_result`
//! block and a client hook all hand their result to [`ArtifactIngest::ingest`],
//! which normalises it into the typed artifact model, resolves the execution
//! it belongs to (by exact key wherever one exists, and visibly as inferred
//! where none does), scans and redacts it before any row is written, stores
//! the body once by content, and links the artifact to its execution. The
//! same call seen from several vantage points ends as one execution and one
//! artifact, enriched with every key each vantage point knew.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod classify;
mod normalize;
mod persist;
mod resolve;
mod scan;

use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use rmcp::model::CallToolResult;
use serde_json::Value as JsonValue;
use systemprompt_governance::policy::secrets::SecretScanner;
use systemprompt_identifiers::{
    AiToolCallId, ArtifactId, McpExecutionId, McpServerId, McpToolName, SkillId, SkillName,
};
use systemprompt_models::RequestContext;
use systemprompt_models::artifacts::payload_digest;
use systemprompt_models::mcp::{Correlation, ExecutionSource};
use systemprompt_traits::{ConstraintKind, RepositoryError};

use crate::error::{McpDomainError, McpDomainResult};
use crate::repository::{
    ArtifactFindingRepository, ArtifactIngestRepositories, ArtifactPayloadRepository,
    McpArtifactRecord, McpArtifactRepository, ToolResultIngestMarkRepository, ToolUsageRepository,
};

pub use classify::Classified;
pub use normalize::{
    from_canonical_tool_result, from_hook_failure, from_hook_response, from_wire_value,
};
pub use scan::{ArtifactScanner, ScanOutcome};

pub const MAX_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;

pub const FINGERPRINT_WINDOW_SECONDS: i64 = 120;

pub const PROXIMITY_WINDOW_SECONDS: i64 = 30;

const EXECUTION_INDEX: &str = "idx_mcp_artifacts_execution";

#[derive(Debug)]
pub struct IngestRequest {
    pub result: CallToolResult,
    pub tool_name: McpToolName,
    pub server_name: Option<McpServerId>,
    pub ai_tool_call_id: Option<AiToolCallId>,
    pub mcp_execution_id: Option<McpExecutionId>,
    pub ctx: RequestContext,
    pub skill: Option<(SkillId, SkillName)>,
    pub source: ExecutionSource,
    pub started_at: Option<DateTime<Utc>>,
    // JSON: the tool's own arguments, when the vantage point had them.
    pub input: Option<JsonValue>,
}

/// What the ingest stored and, when the scanner rewrote the body, what the
/// caller must put on the wire in place of its own copy.
///
/// `stored_body` is the artifact body as persisted (the header alone for a
/// result over [`MAX_PAYLOAD_BYTES`]); `redacted_body` is `Some` only when
/// `secret_redactions > 0` and then carries the whole scanned body, so a
/// caller never has to re-read the row to learn whether its unredacted copy
/// is safe to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestOutcome {
    pub mcp_execution_id: McpExecutionId,
    pub artifact_id: ArtifactId,
    pub created: bool,
    pub is_structured: bool,
    pub correlation: Correlation,
    pub findings: usize,
    pub secret_redactions: usize,
    // JSON: the persisted artifact body.
    pub stored_body: JsonValue,
    // JSON: the scanned body when the scanner rewrote it.
    pub redacted_body: Option<JsonValue>,
}

pub struct ArtifactIngest {
    artifacts: Arc<McpArtifactRepository>,
    payloads: Arc<ArtifactPayloadRepository>,
    findings: Arc<ArtifactFindingRepository>,
    executions: Arc<ToolUsageRepository>,
    ingest_marks: Arc<ToolResultIngestMarkRepository>,
    secrets: Option<Arc<SecretScanner>>,
    scanners: RwLock<Vec<Arc<dyn ArtifactScanner>>>,
}

impl std::fmt::Debug for ArtifactIngest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtifactIngest")
            .field("secret_scanner", &self.secrets.is_some())
            .field(
                "scanners",
                &self.scanners.read().map(|s| s.len()).unwrap_or_default(),
            )
            .finish_non_exhaustive()
    }
}

impl ArtifactIngest {
    #[must_use]
    pub fn new(repos: ArtifactIngestRepositories, secrets: Option<Arc<SecretScanner>>) -> Self {
        Self {
            artifacts: repos.artifacts,
            payloads: repos.payloads,
            findings: repos.findings,
            executions: repos.executions,
            ingest_marks: repos.ingest_marks,
            secrets,
            scanners: RwLock::new(Vec::new()),
        }
    }

    pub fn from_db(
        db: &systemprompt_database::DbPool,
        secrets: Option<Arc<SecretScanner>>,
    ) -> Self {
        Self::new(ArtifactIngestRepositories::new(db), secrets)
    }

    pub fn register_scanner(&self, scanner: Arc<dyn ArtifactScanner>) {
        match self.scanners.write() {
            Ok(mut scanners) => scanners.push(scanner),
            Err(poisoned) => poisoned.into_inner().push(scanner),
        }
    }

    pub(super) fn scanners(&self) -> Vec<Arc<dyn ArtifactScanner>> {
        match self.scanners.read() {
            Ok(scanners) => scanners.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    #[must_use]
    pub fn artifacts(&self) -> &McpArtifactRepository {
        &self.artifacts
    }

    #[must_use]
    pub fn ingest_marks(&self) -> &ToolResultIngestMarkRepository {
        &self.ingest_marks
    }

    #[must_use]
    pub fn payloads(&self) -> &ArtifactPayloadRepository {
        &self.payloads
    }

    #[must_use]
    pub fn findings_repository(&self) -> &ArtifactFindingRepository {
        &self.findings
    }

    pub async fn ingest(&self, request: IngestRequest) -> McpDomainResult<IngestOutcome> {
        let request = resolve::disown_foreign_call_id(self, request).await?;
        let classified = classify::classify(&request);
        let raw_digest = payload_digest(&classified.body);

        let resolved =
            resolve::resolve_execution(self, &request, &classified, &raw_digest.sha256).await?;

        if let Some(existing) = self
            .artifacts
            .find_by_execution_id(&resolved.mcp_execution_id)
            .await?
        {
            resolve::enrich_existing(self, &request, &resolved, &existing).await?;
            return Ok(IngestOutcome::existing(resolved, existing));
        }

        let redacted =
            scan::scan_body(self, &request, classified.body.clone(), &raw_digest).await?;
        let (scanned, redacted_body) = if raw_digest.byte_len > MAX_PAYLOAD_BYTES {
            redacted.truncate(classified.header_only(&request), &raw_digest)
        } else {
            (redacted, None)
        };

        let artifact_id = classified
            .meta_artifact_id
            .clone()
            .unwrap_or_else(ArtifactId::generate);
        let stored_digest = payload_digest(&scanned.body);
        let byte_len = i32::try_from(stored_digest.byte_len).unwrap_or(i32::MAX);
        self.payloads
            .upsert_payload(&stored_digest.sha256, byte_len, &scanned.body)
            .await?;

        let create = persist::create_record(&persist::NewArtifact {
            request: &request,
            classified: &classified,
            resolved: &resolved,
            scanned: &scanned,
            artifact_id: &artifact_id,
            stored_digest: &stored_digest,
            byte_len,
        })?;
        if let Err(error) = self.artifacts.save(&create).await {
            return self.adopt_concurrent(error, &request, resolved).await;
        }
        if !scanned.findings.is_empty() {
            self.findings
                .insert_findings(&artifact_id, &scanned.findings)
                .await?;
        }
        self.executions
            .mark_correlated(
                &resolved.mcp_execution_id,
                request.ai_tool_call_id.as_ref(),
                resolved.correlation,
                Some(&stored_digest.sha256),
            )
            .await?;

        tracing::info!(
            artifact_id = %artifact_id,
            mcp_execution_id = %resolved.mcp_execution_id,
            source = %request.source,
            correlation = %resolved.correlation,
            is_structured = classified.is_structured,
            findings = scanned.findings.len(),
            "Artifact ingested"
        );

        Ok(IngestOutcome::created(
            resolved,
            artifact_id,
            classified.is_structured,
            scanned,
            redacted_body,
        ))
    }
}

impl ArtifactIngest {
    // Why: two vantage points, or two replicas replaying one history, can both
    // find no artifact for an execution and both save one. The unique index on
    // the execution keeps the first; the second takes it as already stored.
    async fn adopt_concurrent(
        &self,
        error: McpDomainError,
        request: &IngestRequest,
        resolved: resolve::ResolvedExecution,
    ) -> McpDomainResult<IngestOutcome> {
        if !is_execution_taken(&error) {
            return Err(error);
        }
        let Some(existing) = self
            .artifacts
            .find_by_execution_id(&resolved.mcp_execution_id)
            .await?
        else {
            return Err(error);
        };
        resolve::enrich_existing(self, request, &resolved, &existing).await?;
        Ok(IngestOutcome::existing(resolved, existing))
    }
}

fn is_execution_taken(error: &McpDomainError) -> bool {
    matches!(
        error,
        McpDomainError::Repository(RepositoryError::Constraint {
            kind: ConstraintKind::Unique,
            constraint,
            ..
        }) if constraint == EXECUTION_INDEX
    )
}

impl IngestOutcome {
    fn existing(resolved: resolve::ResolvedExecution, existing: McpArtifactRecord) -> Self {
        let secret_redactions = usize::try_from(existing.secret_redactions).unwrap_or(0);
        let stored_body = existing
            .data
            .get("artifact")
            .cloned()
            .unwrap_or(JsonValue::Null);
        Self {
            mcp_execution_id: resolved.mcp_execution_id,
            artifact_id: existing.artifact_id,
            created: false,
            is_structured: existing.is_structured,
            correlation: resolved.correlation,
            findings: 0,
            secret_redactions,
            redacted_body: (secret_redactions > 0).then(|| stored_body.clone()),
            stored_body,
        }
    }

    // JSON: artifact ingest payload — redacted MCP structured content, schema-less.
    fn created(
        resolved: resolve::ResolvedExecution,
        artifact_id: ArtifactId,
        is_structured: bool,
        scanned: ScanOutcome,
        redacted_body: Option<JsonValue>,
    ) -> Self {
        let ScanOutcome {
            body: stored_body,
            findings,
            secret_redactions,
        } = scanned;
        Self {
            mcp_execution_id: resolved.mcp_execution_id,
            artifact_id,
            created: true,
            is_structured,
            correlation: resolved.correlation,
            findings: findings.len(),
            secret_redactions,
            redacted_body: (secret_redactions > 0)
                .then(|| redacted_body.unwrap_or_else(|| stored_body.clone())),
            stored_body,
        }
    }
}
