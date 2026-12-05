//! How the broker reaches an MCP server as the viewer.
//!
//! An implementation runs the call through core's MCP client with the
//! viewer's own request context ([`LivePageActor::session`]), so the server's
//! own authentication, its scopes and a connector's per-user OAuth apply as
//! they do for any of the viewer's calls; nothing is decided here that the
//! client or the server decides. The `_as` calls carry that session; an
//! implementation that needs none answers the plain calls, which the `_as`
//! calls default to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

// JSON: MCP-protocol boundary, a tool's arguments and result are schema-less.
use serde_json::Value;
use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_models::RequestContext;
use systemprompt_models::ai::tools::McpToolHint;
use systemprompt_models::auth::AuthenticatedUser;

use super::LivePageRefusal;

/// The live-page tool seam as a host holds it.
pub type DynLivePageTools = Arc<dyn LivePageTools>;

/// A tool a server lists for the viewer.
///
/// It carries the server's own hint about its effects and the digest of its
/// input schema (`systemprompt_models::documents::live_pages::schema_digest`),
/// absent when the server lists none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTool {
    pub name: McpToolName,
    pub hint: McpToolHint,
    pub schema: Option<String>,
}

/// The person a call is made as: their account and, when the request carries
/// it, their session.
#[derive(Debug, Clone, Copy)]
pub struct LivePageActor<'a> {
    pub user: &'a AuthenticatedUser,
    pub session: Option<&'a RequestContext>,
}

/// MCP tool listing and calling as one person; held as `Arc<dyn
/// LivePageTools>`, hence `#[async_trait]`.
#[async_trait::async_trait]
pub trait LivePageTools: Send + Sync {
    async fn list_tools(
        &self,
        viewer: &AuthenticatedUser,
        server: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal>;

    // JSON: MCP-protocol boundary, the tool's arguments and result.
    async fn call_tool(
        &self,
        viewer: &AuthenticatedUser,
        server: &McpServerId,
        tool: &McpToolName,
        arguments: Value,
    ) -> Result<Value, LivePageRefusal>;

    async fn list_tools_as(
        &self,
        actor: LivePageActor<'_>,
        server: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal> {
        self.list_tools(actor.user, server).await
    }

    // JSON: MCP-protocol boundary, the tool's arguments and result.
    async fn call_tool_as(
        &self,
        actor: LivePageActor<'_>,
        server: &McpServerId,
        tool: &McpToolName,
        arguments: Value,
    ) -> Result<Value, LivePageRefusal> {
        self.call_tool(actor.user, server, tool, arguments).await
    }
}
