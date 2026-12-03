//! The live-page seams of a host that keeps no live-page state and reaches
//! no MCP proxy: no document is a live page, and every call is refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
// JSON: MCP-protocol boundary, a tool's arguments and result are schema-less.
use serde_json::Value;
use systemprompt_identifiers::{DocumentId, McpServerId, McpToolName, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::live_pages::LivePageCode;

use super::{
    ApprovalKey, CachedCall, CallKey, ConsentRecord, ListedTool, LivePageRefusal, LivePageStore,
    LivePageStoreError, LivePageTools, StoredManifest, ToolCallAudit,
};

/// A [`LivePageStore`] that holds nothing and records nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct LivePagesStoreUnavailable;

#[async_trait::async_trait]
impl LivePageStore for LivePagesStoreUnavailable {
    async fn find_manifest(
        &self,
        _document: &DocumentId,
    ) -> Result<Option<StoredManifest>, LivePageStoreError> {
        Ok(None)
    }

    async fn list_consents(
        &self,
        _user: &UserId,
        _document: &DocumentId,
    ) -> Result<Vec<ConsentRecord>, LivePageStoreError> {
        Ok(Vec::new())
    }

    async fn set_consent(
        &self,
        _user: &UserId,
        _document: &DocumentId,
        _consent: &ConsentRecord,
    ) -> Result<(), LivePageStoreError> {
        Err(LivePageStoreError::Unavailable)
    }

    async fn delete_consent(
        &self,
        _user: &UserId,
        _document: &DocumentId,
        _scope: &str,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }

    async fn insert_approval(
        &self,
        _approval: &ApprovalKey,
        _expires_at: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        Err(LivePageStoreError::Unavailable)
    }

    async fn delete_approval(&self, _approval: &ApprovalKey) -> Result<bool, LivePageStoreError> {
        Ok(false)
    }

    async fn find_cached_call(
        &self,
        _key: &CallKey,
    ) -> Result<Option<CachedCall>, LivePageStoreError> {
        Ok(None)
    }

    // JSON: the cached result of an MCP tool call, schema-less.
    async fn set_cached_call(
        &self,
        _key: &CallKey,
        _result: &Value,
        _expires_at: DateTime<Utc>,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }

    async fn delete_cached_calls(
        &self,
        _user: &UserId,
        _document: &DocumentId,
        _server: Option<&McpServerId>,
    ) -> Result<(), LivePageStoreError> {
        Ok(())
    }

    async fn insert_tool_call(&self, _audit: &ToolCallAudit) -> Result<(), LivePageStoreError> {
        Err(LivePageStoreError::Unavailable)
    }
}

/// A [`LivePageTools`] that reaches no server.
#[derive(Debug, Clone, Copy, Default)]
pub struct LivePageToolsUnavailable;

const UNREACHABLE: &str = "this instance cannot reach its own MCP proxy";

#[async_trait::async_trait]
impl LivePageTools for LivePageToolsUnavailable {
    async fn list_tools(
        &self,
        _viewer: &AuthenticatedUser,
        _server: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal> {
        Err(LivePageRefusal::new(
            LivePageCode::ServerUnavailable,
            UNREACHABLE,
        ))
    }

    // JSON: MCP-protocol boundary, the tool's arguments and result.
    async fn call_tool(
        &self,
        _viewer: &AuthenticatedUser,
        _server: &McpServerId,
        _tool: &McpToolName,
        _arguments: Value,
    ) -> Result<Value, LivePageRefusal> {
        Err(LivePageRefusal::new(
            LivePageCode::ServerUnavailable,
            UNREACHABLE,
        ))
    }
}
