//! [`LivePageRepository`]: the live-page state in Postgres, the
//! [`LivePageStore`] a host with the document store binds.
//!
//! Manifests (`live_page_manifests`), consents (`live_page_consents`),
//! one-shot approvals (`live_page_approvals`), cached reads
//! (`live_page_call_cache`) and the call audit (`live_page_tool_calls`).
//! Every query runs on the write pool, so a consent or an approval is read
//! back on the node that recorded it without replica lag.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod calls;
mod pages;

use std::sync::Arc;

use chrono::{DateTime, Utc};
// JSON: MCP-protocol boundary, a cached tool result is schema-less.
use serde_json::Value;
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{DocumentId, McpServerId, UserId};

use super::{
    ApprovalKey, CachedCall, CallKey, ConsentRecord, LivePageStore, LivePageStoreError,
    StoredManifest, ToolCallAudit,
};

fn failed(error: sqlx::Error) -> LivePageStoreError {
    LivePageStoreError::Backend(Box::new(error))
}

/// The live-page state of one database.
#[derive(Debug, Clone)]
pub struct LivePageRepository {
    pool: Arc<PgPool>,
}

impl LivePageRepository {
    #[must_use]
    pub fn new(db: &DbPool) -> Self {
        Self {
            pool: db.write_pool(),
        }
    }

    pub async fn set_manifest(
        &self,
        document: &DocumentId,
        manifest: &StoredManifest,
        declared_by: &UserId,
    ) -> Result<(), LivePageStoreError> {
        pages::set_manifest(&self.pool, document, manifest, declared_by)
            .await
            .map_err(failed)
    }

    pub async fn delete_manifest(&self, document: &DocumentId) -> Result<(), LivePageStoreError> {
        pages::delete_manifest(&self.pool, document)
            .await
            .map_err(failed)
    }
}

#[async_trait::async_trait]
impl LivePageStore for LivePageRepository {
    async fn find_manifest(
        &self,
        document: &DocumentId,
    ) -> Result<Option<StoredManifest>, LivePageStoreError> {
        pages::find_manifest(&self.pool, document)
            .await
            .map_err(failed)
    }

    async fn list_consents(
        &self,
        user: &UserId,
        document: &DocumentId,
    ) -> Result<Vec<ConsentRecord>, LivePageStoreError> {
        pages::list_consents(&self.pool, user, document)
            .await
            .map_err(failed)
    }

    async fn set_consent(
        &self,
        user: &UserId,
        document: &DocumentId,
        consent: &ConsentRecord,
    ) -> Result<(), LivePageStoreError> {
        pages::set_consent(&self.pool, user, document, consent)
            .await
            .map_err(failed)
    }

    async fn delete_consent(
        &self,
        user: &UserId,
        document: &DocumentId,
        scope: &str,
    ) -> Result<(), LivePageStoreError> {
        pages::delete_consent(&self.pool, user, document, scope)
            .await
            .map_err(failed)
    }

    async fn insert_approval(
        &self,
        approval: &ApprovalKey,
        expires_at: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        calls::insert_approval(&self.pool, approval, expires_at)
            .await
            .map_err(failed)
    }

    async fn delete_approval(&self, approval: &ApprovalKey) -> Result<bool, LivePageStoreError> {
        calls::delete_approval(&self.pool, approval)
            .await
            .map_err(failed)
    }

    async fn find_cached_call(
        &self,
        key: &CallKey,
    ) -> Result<Option<CachedCall>, LivePageStoreError> {
        calls::find_cached_call(&self.pool, key)
            .await
            .map_err(failed)
    }

    async fn set_cached_call(
        &self,
        key: &CallKey,
        // JSON: MCP-protocol boundary, a tool's result is schema-less.
        result: &Value,
        expires_at: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        calls::set_cached_call(&self.pool, key, result, expires_at)
            .await
            .map_err(failed)
    }

    async fn delete_cached_calls(
        &self,
        user: &UserId,
        document: &DocumentId,
        server: Option<&McpServerId>,
    ) -> Result<(), LivePageStoreError> {
        calls::delete_cached_calls(&self.pool, user, document, server)
            .await
            .map_err(failed)
    }

    async fn insert_tool_call(&self, audit: &ToolCallAudit) -> Result<(), LivePageStoreError> {
        calls::insert_tool_call(&self.pool, audit)
            .await
            .map_err(failed)
    }

    async fn set_manifest(
        &self,
        document: &DocumentId,
        manifest: &StoredManifest,
        declared_by: &UserId,
    ) -> Result<(), LivePageStoreError> {
        pages::set_manifest(&self.pool, document, manifest, declared_by)
            .await
            .map_err(failed)
    }

    async fn delete_manifest(&self, document: &DocumentId) -> Result<(), LivePageStoreError> {
        pages::delete_manifest(&self.pool, document)
            .await
            .map_err(failed)
    }
}
