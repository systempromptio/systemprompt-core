//! MCP client.
//!
//! Connects to running MCP servers over streamable HTTP, lists their tools,
//! executes tool calls, and validates reachability.
//!
//! Sampling and roots are neither implemented nor advertised in
//! [`rmcp::model::ClientCapabilities`] (both deprecated by SEP-2577, and
//! servicing `create_message` would let a third-party MCP server spend our
//! inference budget under our credentials). Elicitation is advertised only
//! when an [`ElicitationDelegate`] is installed; the
//! `io.modelcontextprotocol/tasks` extension is always advertised and task
//! handles are polled to completion.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::error::McpDomainResult;
use crate::services::deployment::DeploymentService;
use rmcp::ServiceExt;
use rmcp::model::{ClientConfig, Implementation, ProtocolVersion};
use rmcp::transport::streamable_http_client::{
    StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
};
use systemprompt_identifiers::McpServerId;
use systemprompt_manifest::Config;
use systemprompt_models::ai::tools::{McpTool, McpToolHint};
use systemprompt_security::credential::TokenCache;
use systemprompt_traits::SecretLookup;

mod bounded_sse;
mod capabilities;
mod challenge;
mod elicitation;
pub mod external_auth;
mod external_proxy;
mod handler;
mod handshake;
pub mod http_client_with_context;
mod invocation;
mod tasks;
mod types;
mod validation;

pub use challenge::{AuthChallenge, McpTransportError};
pub use elicitation::{ElicitationDelegate, SharedElicitationDelegate, handle_elicitation};
pub use external_proxy::ExternalProxyTarget;
pub use handler::McpClientHandler;
pub use http_client_with_context::{HttpClientWithContext, McpClientLimits};
pub use invocation::execute_tool_call;
pub use types::{McpConnectionResult, McpHealthStatus, McpProtocolInfo, ValidationResult};
pub use validation::{
    rewrite_url_for_internal_use, validate_connection, validate_connection_by_url,
    validate_hosted_service,
};

#[derive(Debug, Clone)]
pub struct McpClient {
    connector_tokens: Arc<TokenCache>,
    deployments: DeploymentService,
    config: Arc<Config>,
    secrets: Arc<dyn SecretLookup>,
    limits: McpClientLimits,
}

impl McpClient {
    #[must_use]
    pub const fn new(
        connector_tokens: Arc<TokenCache>,
        deployments: DeploymentService,
        config: Arc<Config>,
        secrets: Arc<dyn SecretLookup>,
        limits: McpClientLimits,
    ) -> Self {
        Self {
            connector_tokens,
            deployments,
            config,
            secrets,
            limits,
        }
    }

    pub async fn list_tools(
        &self,
        server_config: &systemprompt_models::mcp::McpServerConfig,
        context: &systemprompt_models::RequestContext,
    ) -> McpDomainResult<Vec<McpTool>> {
        self.list_tools_hinted(server_config, context)
            .await
            .map(|tools| tools.into_iter().map(|(tool, _)| tool).collect())
    }

    pub async fn list_tools_hinted(
        &self,
        server_config: &systemprompt_models::mcp::McpServerConfig,
        context: &systemprompt_models::RequestContext,
    ) -> McpDomainResult<Vec<(McpTool, McpToolHint)>> {
        let service_id = McpServerId::try_new(server_config.name.as_str()).map_err(|e| {
            crate::McpDomainError::invalid_configuration("invalid MCP server name", e)
        })?;
        let transport = self.build_transport(server_config, context, false).await?;

        let client_info = ClientConfig::new(
            capabilities::client_capabilities(false),
            Implementation::new("systemprompt-mcp-client", "1.0.0"),
        )
        .with_protocol_version(ProtocolVersion::V_2026_07_28);

        let client = client_info.serve(transport).await?;
        let all_tools = client.list_all_tools().await?;

        let tool_metadata = &server_config.tools;

        let mut tools = Vec::new();
        for tool in all_tools {
            let hint = tool
                .annotations
                .as_ref()
                .map_or(McpToolHint::Unmarked, |annotations| {
                    McpToolHint::from_annotations(
                        annotations.read_only_hint,
                        annotations.destructive_hint,
                    )
                });
            let input_schema = serde_json::to_value(tool.input_schema).map_err(|e| {
                crate::error::McpDomainError::operation(
                    format!("Failed to serialize input schema for tool '{}'", tool.name),
                    e,
                )
            })?;

            let output_schema = tool
                .output_schema
                .map(|schema| {
                    serde_json::to_value(schema.as_ref()).map_err(|e| {
                        crate::error::McpDomainError::operation(
                            format!("Failed to serialize output schema for tool '{}'", tool.name),
                            e,
                        )
                    })
                })
                .transpose()?;

            let tool_meta = tool_metadata.get(tool.name.as_ref());
            let terminal_on_success = tool_meta.is_some_and(|m| m.terminal_on_success);

            let model_config = tool_meta
                .and_then(|m| m.model_config.clone())
                .or_else(|| server_config.model_config.clone());

            tools.push((
                McpTool {
                    name: tool.name.to_string(),
                    description: tool.description.map(|d| d.to_string()),
                    input_schema: Some(input_schema),
                    output_schema,
                    service_id: service_id.clone(),
                    terminal_on_success,
                    model_config,
                },
                hint,
            ));
        }

        client.cancel().await?;
        Ok(tools)
    }

    // JSON: MCP-protocol boundary — schema-less tool arguments mandated by the
    // spec.
    pub async fn call_tool(
        &self,
        server_config: &systemprompt_models::mcp::McpServerConfig,
        name: String,
        arguments: Option<serde_json::Value>,
        context: &systemprompt_models::RequestContext,
    ) -> McpDomainResult<systemprompt_models::CallToolResult> {
        self.call_tool_with_elicitation(server_config, name, arguments, context, None)
            .await
    }

    // JSON: MCP-protocol boundary — schema-less tool arguments mandated by the
    // spec.
    #[expect(
        clippy::too_many_arguments,
        reason = "the MCP call shape (server, tool, arguments, caller context, elicitation) is the protocol's; bundling it would only rename the fields"
    )]
    pub async fn call_tool_with_elicitation(
        &self,
        server_config: &systemprompt_models::mcp::McpServerConfig,
        name: String,
        arguments: Option<serde_json::Value>,
        context: &systemprompt_models::RequestContext,
        elicitation: Option<SharedElicitationDelegate>,
    ) -> McpDomainResult<systemprompt_models::CallToolResult> {
        let service_name = server_config.name.as_str();
        let transport = self
            .build_transport(server_config, context, elicitation.is_some())
            .await?;
        let request_timeout = self.limits.request_timeout();
        tokio::time::timeout(
            request_timeout,
            execute_tool_call(transport, service_name, &name, arguments, elicitation),
        )
        .await
        .unwrap_or_else(|_elapsed| {
            Err(crate::McpDomainError::Timeout {
                server: service_name.to_owned(),
                after_ms: u64::try_from(request_timeout.as_millis()).unwrap_or(u64::MAX),
            })
        })
    }

    async fn build_transport(
        &self,
        server_config: &systemprompt_models::mcp::McpServerConfig,
        context: &systemprompt_models::RequestContext,
        with_elicitation: bool,
    ) -> McpDomainResult<StreamableHttpClientTransport<HttpClientWithContext>> {
        build_transport(self, server_config, context, with_elicitation).await
    }
}

fn transport_unavailable(server: &str, error: McpTransportError) -> crate::McpDomainError {
    crate::McpDomainError::ConnectionFailed {
        server: server.to_owned(),
        source: Box::new(error),
    }
}

async fn build_transport(
    client: &McpClient,
    server_config: &systemprompt_models::mcp::McpServerConfig,
    context: &systemprompt_models::RequestContext,
    with_elicitation: bool,
) -> McpDomainResult<StreamableHttpClientTransport<HttpClientWithContext>> {
    let config = &*client.config;
    let raw_url = server_config.call_url(&config.api_server_url);
    let url = if server_config.is_external() {
        raw_url
    } else {
        rewrite_url_for_internal_use(&raw_url, config)
    };

    let mut transport_config = StreamableHttpClientTransportConfig::with_uri(url.as_str());

    let client = if let Some(ext) = server_config.external_auth.as_ref() {
        let bearer =
            external_auth::resolve_external_bearer(client, ext, context, &server_config.name)
                .await?;
        let outbound = external_auth::outbound_headers(
            ext,
            &bearer,
            &server_config.headers,
            &server_config.name,
        )?;
        HttpClientWithContext::external(context.clone(), outbound, client.limits)
            .map_err(|e| transport_unavailable(&server_config.name, e))?
            .with_client_capabilities(capabilities::client_capabilities(with_elicitation))
    } else {
        if server_config.oauth.required {
            let Some(user_token) = context.auth_token() else {
                return Err(crate::error::McpDomainError::AuthRequired(
                    crate::error::AuthRequirement::UserJwt,
                ));
            };
            // Why: rmcp passes `auth_header` to `bearer_auth`, which adds the Bearer
            // prefix.
            transport_config = transport_config.auth_header(user_token.as_str().to_owned());
        }
        let outbound =
            external_auth::static_outbound_headers(&server_config.headers, &server_config.name)?;
        HttpClientWithContext::forwarding(context.clone(), outbound, client.limits)
            .map_err(|e| transport_unavailable(&server_config.name, e))?
            .with_client_capabilities(capabilities::client_capabilities(with_elicitation))
    };

    Ok(StreamableHttpClientTransport::with_client(
        client,
        transport_config,
    ))
}
