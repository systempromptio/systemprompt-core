//! Where a live page's state lives: its manifest, its viewers' consents,
//! one-shot approvals, cached reads and the audit row of every call.
//!
//! [`super::LivePageRepository`] keeps them in the documents member's
//! `live_page_*` tables; a host without them binds
//! [`super::LivePagesStoreUnavailable`], which records no manifest.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
// JSON: MCP-protocol boundary, a cached tool result is schema-less.
use serde_json::Value;
use systemprompt_identifiers::{DocumentId, McpServerId, McpToolName, UserId};
use systemprompt_models::documents::live_pages::Capabilities;

/// Why the live-page store could not answer.
#[derive(Debug, thiserror::Error)]
pub enum LivePageStoreError {
    #[error("this host keeps no live-page state")]
    Unavailable,
    #[error("the live-page store failed: {0}")]
    Backend(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// A recorded manifest and the contract version it was written against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredManifest {
    pub capabilities: Capabilities,
    pub contract_version: String,
}

/// One viewer's standing decision on one scope of one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentRecord {
    pub scope: String,
    pub granted: bool,
}

/// The identity of one call by one viewer on one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallKey {
    pub user: UserId,
    pub document: DocumentId,
    pub server: McpServerId,
    pub tool: McpToolName,
    pub input_hash: String,
}

/// A one-shot approval bound to exactly one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalKey {
    pub id: String,
    pub call: CallKey,
}

/// A stored read and when it was stored.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedCall {
    // JSON: MCP-protocol boundary, a tool's result is schema-less.
    pub result: Value,
    pub stored_at: DateTime<Utc>,
}

/// How a call that ran was admitted: as an operator-listed read, or on the
/// viewer's one-shot approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallPath {
    Read,
    Approved,
}

impl CallPath {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Approved => "approved",
        }
    }
}

/// The audit row of one call, never its input or result.
///
/// It holds the outcome, the duration, the hash of the input (absent when the
/// input was not a JSON object) and how the call was admitted (absent when it
/// was refused before it ran).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallAudit {
    pub user: UserId,
    pub document: DocumentId,
    pub server: McpServerId,
    pub tool: McpToolName,
    pub outcome: &'static str,
    pub duration_ms: i32,
    pub input_hash: Option<String>,
    pub path: Option<CallPath>,
}

/// The storage a live-page broker reads and writes.
///
/// Held as `Arc<dyn LivePageStore>` by the routes, hence `async_trait`.
#[async_trait::async_trait]
pub trait LivePageStore: Send + Sync {
    async fn find_manifest(
        &self,
        document: &DocumentId,
    ) -> Result<Option<StoredManifest>, LivePageStoreError>;

    async fn list_consents(
        &self,
        user: &UserId,
        document: &DocumentId,
    ) -> Result<Vec<ConsentRecord>, LivePageStoreError>;

    async fn set_consent(
        &self,
        user: &UserId,
        document: &DocumentId,
        consent: &ConsentRecord,
    ) -> Result<(), LivePageStoreError>;

    async fn delete_consent(
        &self,
        user: &UserId,
        document: &DocumentId,
        scope: &str,
    ) -> Result<(), LivePageStoreError>;

    async fn insert_approval(
        &self,
        approval: &ApprovalKey,
        expires_at: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError>;

    async fn delete_approval(&self, approval: &ApprovalKey) -> Result<bool, LivePageStoreError>;

    async fn find_cached_call(
        &self,
        key: &CallKey,
    ) -> Result<Option<CachedCall>, LivePageStoreError>;

    async fn set_cached_call(
        &self,
        key: &CallKey,
        // JSON: MCP-protocol boundary, a tool's result is schema-less.
        result: &Value,
        expires_at: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError>;

    async fn delete_cached_calls(
        &self,
        user: &UserId,
        document: &DocumentId,
        server: Option<&McpServerId>,
    ) -> Result<(), LivePageStoreError>;

    async fn insert_tool_call(&self, audit: &ToolCallAudit) -> Result<(), LivePageStoreError>;

    async fn set_manifest(
        &self,
        _document: &DocumentId,
        _manifest: &StoredManifest,
        _declared_by: &UserId,
    ) -> Result<(), LivePageStoreError> {
        Err(LivePageStoreError::Unavailable)
    }

    async fn delete_manifest(&self, _document: &DocumentId) -> Result<(), LivePageStoreError> {
        Err(LivePageStoreError::Unavailable)
    }
}
