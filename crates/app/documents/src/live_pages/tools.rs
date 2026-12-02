//! How the broker reaches an MCP server as the viewer.
//!
//! An implementation runs the call through the instance's own MCP proxy with
//! the viewer's own session, so the proxy authenticates the viewer, checks
//! the server's scopes and resolves a connector's per-user OAuth; nothing is
//! decided here that the proxy or the server decides.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

// JSON: MCP-protocol boundary, a tool's arguments and result are schema-less.
use serde_json::Value;
use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_models::auth::AuthenticatedUser;

use super::LivePageRefusal;

/// A tool a server lists for the viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTool {
    pub name: McpToolName,
    pub read_only: bool,
}

/// MCP tool listing and calling as one person.
#[async_trait::async_trait]
pub trait LivePageTools: Send + Sync {
    async fn list_tools(
        &self,
        viewer: &AuthenticatedUser,
        server: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal>;

    async fn call_tool(
        &self,
        viewer: &AuthenticatedUser,
        server: &McpServerId,
        tool: &McpToolName,
        arguments: Value,
    ) -> Result<Value, LivePageRefusal>;
}
