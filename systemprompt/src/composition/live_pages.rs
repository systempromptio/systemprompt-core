//! [`LivePageToolsExtension`] (`live_page_tools`): the live-page tool seam
//! over core's MCP client, provided at the composition root that may name
//! both the files and the MCP capabilities.
//!
//! A page's tools are listed and called the way an agent's source is: with
//! core's [`McpClient`] and the viewer's own request context, so a managed
//! server sees the viewer's token and checks its own scopes and tool access,
//! and an external server gets the viewer's per-user connector token through
//! core's `external_auth`; nothing here signs or mints. A call without the
//! viewer's session is refused (`reauth`), never made as someone else.
//! The listing carries each tool's annotations as a hint and the digest of its
//! input schema; the broker treats a tool as a read only when the operator's
//! policy lists it pinned to that digest and the server marks it read-only,
//! within the policy's per-minute bound, so every other call needs the
//! viewer's one-shot approval: deny by default.
//! The member provides [`DynLivePageTools`]: this seam when the node holds
//! what core's client is built from, the refusing seam otherwise. The files
//! member reads it when it mounts the live-page routes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
// JSON: MCP-protocol boundary, a tool's arguments and result are schema-less.
use serde_json::Value;
use systemprompt_documents::live_pages::{
    DynLivePageTools, ListedTool, LivePageActor, LivePageRefusal, LivePageTools,
    LivePageToolsUnavailable,
};
use systemprompt_extension::prelude::*;
use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_manifest::Config;
use systemprompt_manifest::services::{ServicesView, SystemAdmin};
use systemprompt_mcp::McpDomainError;
use systemprompt_mcp::services::DeploymentService;
use systemprompt_mcp::services::client::{McpClient, McpClientLimits};
use systemprompt_mcp::services::registry::RegistryService;
use systemprompt_models::RequestContext;
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::live_pages::{LivePageCode, schema_digest};
use systemprompt_models::mcp::McpServerConfig;
use systemprompt_security::credential::TokenCache;
use systemprompt_traits::SecretLookup;

const NO_SESSION: &str = "the page's tools are reached with the viewer's own session";

/// The page's tool calls through core's MCP client, as the viewer.
#[derive(Debug, Clone)]
pub struct McpLivePageTools {
    client: Arc<McpClient>,
    registry: RegistryService,
}

impl McpLivePageTools {
    #[must_use]
    pub const fn new(client: Arc<McpClient>, registry: RegistryService) -> Self {
        Self { client, registry }
    }

    fn server(&self, server: &McpServerId) -> Result<McpServerConfig, LivePageRefusal> {
        self.registry.get_server(server.as_str()).map_err(|error| {
            tracing::warn!(%error, %server, "a live page's server could not be resolved");
            LivePageRefusal::new(
                LivePageCode::ServerUnavailable,
                "this MCP server is not available",
            )
        })
    }
}

/// The composition member that provides the live-page tool seam.
#[derive(Debug, Clone, Copy, Default)]
pub struct LivePageToolsExtension;

impl Extension for LivePageToolsExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "live_page_tools",
            name: "Live-page tools",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        c.provide(live_page_tools);
        Ok(())
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is the provide fn's"
)]
fn live_page_tools(r: &Resolved<'_>) -> Result<DynLivePageTools, ProvideError> {
    if let Some(tools) = mcp_tools(r) {
        return Ok(Arc::new(tools));
    }
    tracing::info!("the MCP client is not built here; live pages reach no tool");
    Ok(Arc::new(LivePageToolsUnavailable))
}

fn mcp_tools(r: &Resolved<'_>) -> Option<McpLivePageTools> {
    let services = r.optional::<ServicesView>()?;
    let config = r.optional::<Arc<Config>>()?;
    let admin = r.optional::<SystemAdmin>()?;
    let registry = RegistryService::new(admin.id().clone(), services.clone(), Arc::clone(&config));
    let limits = McpClientLimits::from(&services.config().ai.mcp.resilience);
    let client = McpClient::new(
        r.optional::<Arc<TokenCache>>()?,
        DeploymentService::new(services),
        config,
        r.optional::<Arc<dyn SecretLookup>>()?,
        limits,
    );
    Some(McpLivePageTools::new(Arc::new(client), registry))
}

fn session(actor: LivePageActor<'_>) -> Result<&RequestContext, LivePageRefusal> {
    actor
        .session
        .ok_or_else(|| LivePageRefusal::new(LivePageCode::Reauth, NO_SESSION))
}

fn refused(server: &McpServerId, error: McpDomainError) -> LivePageRefusal {
    match error {
        McpDomainError::AuthRequired(_) => LivePageRefusal::new(
            LivePageCode::NeedsReauth,
            "sign in again to reach this server",
        ),
        McpDomainError::ExternalAccountNotConnected { .. } => LivePageRefusal::new(
            LivePageCode::ServerNotConnected,
            "connect your account to this server first",
        ),
        other => {
            tracing::warn!(error = %other, %server, "a live page's server could not be reached");
            LivePageRefusal::new(
                LivePageCode::ServerUnavailable,
                "this MCP server did not answer",
            )
        },
    }
}

#[async_trait]
impl LivePageTools for McpLivePageTools {
    async fn list_tools(
        &self,
        _viewer: &AuthenticatedUser,
        _server: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal> {
        Err(LivePageRefusal::new(LivePageCode::Reauth, NO_SESSION))
    }

    // JSON: MCP-protocol boundary, the tool's arguments and result.
    async fn call_tool(
        &self,
        _viewer: &AuthenticatedUser,
        _server: &McpServerId,
        _tool: &McpToolName,
        _arguments: Value,
    ) -> Result<Value, LivePageRefusal> {
        Err(LivePageRefusal::new(LivePageCode::Reauth, NO_SESSION))
    }

    async fn list_tools_as(
        &self,
        actor: LivePageActor<'_>,
        server: &McpServerId,
    ) -> Result<Vec<ListedTool>, LivePageRefusal> {
        let session = session(actor)?;
        let config = self.server(server)?;
        let tools = self
            .client
            .list_tools_hinted(&config, session)
            .await
            .map_err(|error| refused(server, error))?;
        Ok(tools
            .into_iter()
            .filter_map(|(tool, hint)| {
                let schema = tool.input_schema.as_ref().map(schema_digest);
                McpToolName::try_new(tool.name)
                    .ok()
                    .map(|name| ListedTool { name, hint, schema })
            })
            .collect())
    }

    // JSON: MCP-protocol boundary, the tool's arguments and result.
    async fn call_tool_as(
        &self,
        actor: LivePageActor<'_>,
        server: &McpServerId,
        tool: &McpToolName,
        arguments: Value,
    ) -> Result<Value, LivePageRefusal> {
        let session = session(actor)?;
        let config = self.server(server)?;
        let result = self
            .client
            .call_tool(&config, tool.as_str().to_owned(), Some(arguments), session)
            .await
            .map_err(|error| refused(server, error))?;
        serde_json::to_value(result).map_err(|error| LivePageRefusal::internal(&error))
    }
}
